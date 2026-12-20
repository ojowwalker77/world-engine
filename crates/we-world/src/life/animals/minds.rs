//! Brains in the world: animals of the kinds that have a trained brain live by it instead of
//! the plain group rules.
//!
//! Every such animal carries its own copy of its kind's brain ([`Mind`]). Through each hour it
//! chooses every [`STEP_S`] seconds (every [`FINE_S`] while a hunter and something it hunts
//! are near each other) from what it senses ([`think::encode`], the same senses it trained
//! with), and its body does what it chose under the world's own rules: it walks, trots or
//! runs as far as its legs and breath allow, feeds from the plants under its feet, drinks
//! where there is water, lies down, and pays for all of it in food, water and rest. Nothing
//! tells it where to go or what to do.
//!
//! Hunting is bodies meeting, as in training: a hunter whose body reaches prey's tries to bring
//! it down, at the world's odds of the prey fighting back ([`fights_back`], [`herd_stands`]),
//! less when the prey is running flat out. Meat is eaten by a meat-eater that feeds standing
//! at a carcass.
//!
//! The land is a window on a wider country: an animal that walks over the edge has gone on
//! into it.

use super::body::{Body, Locomotion};
use super::brain::{INPUTS, Mind, Out};
use super::think::{self, Around, EAT_M, FoodSeen, Meat, Other};
use super::*;

/// Seconds between choices while no hunter and prey are near each other.
pub const STEP_S: f32 = 20.0;
/// Seconds between choices while they are.
pub const FINE_S: f32 = 4.0;
/// How near counts, m.
pub const NEAR_M: f32 = 80.0;
/// How close a hunter's body must come to a prey's to try to bring it down, m.
pub const CONTACT_M: f32 = 2.0;
/// How long a hunter needs after a failed try before it can try again, s.
pub const RETRY_S: f32 = 30.0;
/// Others of its kind within this of a prey count as the herd around it, m.
pub const HERD_M: f32 = 15.0;
/// How much of a hunter's odds a prey running at its top speed takes away.
pub const DODGE: f64 = 0.7;

/// The northern kinds: moose, roe deer and mountain hare share the herd prey brain, wolves the
/// hunter brain.
pub const NORTH: [Species; 4] = [
    Species::Moose,
    Species::RoeDeer,
    Species::MountainHare,
    Species::Wolf,
];

/// One animal's brain and what it carries between choices.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    id: u32,
    mind: Mind,
    /// What it chose last.
    doing: Doing,
    lying: bool,
    /// Seconds since the world began when it may next try to bring prey down.
    retry_at: f64,
}

/// Which kinds live by brains, their brains, and each animal's own copy.
#[derive(Clone, Debug, Default)]
pub struct Minds {
    /// Each brain group's trained weights.
    cores: Vec<(Brain, Vec<f32>)>,
    /// Kinds with a brain of their own, used instead of their group's.
    own: Vec<(Species, Vec<f32>)>,
    /// Kinds that live by their group's brain.
    driven: [bool; SPECIES],
    /// In order of id.
    held: Vec<Held>,
    /// Per cell, the nearest water to drink, for `water_month`.
    nearest_water: Vec<usize>,
    water_month: u32,
}

impl Minds {
    /// No brains: every kind lives by the group rules.
    pub fn none() -> Minds {
        Minds::default()
    }

    /// Brains for `kinds` from `cores` (a kind whose group has no core keeps the rules).
    pub fn with(cores: Vec<(Brain, Vec<f32>)>, kinds: &[Species]) -> Minds {
        let mut driven = [false; SPECIES];
        for &s in kinds {
            if cores.iter().any(|(g, _)| *g == s.traits().brain) {
                driven[s as usize] = true;
            }
        }
        Minds {
            cores,
            driven,
            water_month: u32::MAX,
            ..Minds::default()
        }
    }

    /// Brains for the northern kinds ([`NORTH`]) from a herd prey and a hunter brain.
    pub fn north(herd_prey: Vec<f32>, hunter: Vec<f32>) -> Minds {
        Minds::with(
            vec![(Brain::HerdPrey, herd_prey), (Brain::Hunter, hunter)],
            &NORTH,
        )
    }

    /// Whether kind `s` lives by a brain.
    pub fn drives(&self, s: Species) -> bool {
        self.driven[s as usize]
    }

    /// Whether any kind lives by a brain.
    pub fn any(&self) -> bool {
        self.driven.iter().any(|&d| d)
    }

    /// What a brain-led animal chose last, if it is one.
    pub fn doing(&self, id: u32) -> Option<Doing> {
        self.held
            .binary_search_by_key(&id, |h| h.id)
            .ok()
            .map(|k| self.held[k].doing)
    }

    /// Kind `s` lives by a brain of its own, `w`, instead of its group's.
    pub fn own(mut self, s: Species, w: Vec<f32>) -> Minds {
        self.driven[s as usize] = true;
        self.own.retain(|(k, _)| *k != s);
        self.own.push((s, w));
        self
    }

    fn core(&self, s: Species) -> &[f32] {
        if let Some((_, w)) = self.own.iter().find(|(k, _)| *k == s) {
            return w;
        }
        let g = s.traits().brain;
        &self.cores.iter().find(|(b, _)| *b == g).unwrap().1
    }

    pub(super) fn hash_into(&self, h: &mut StateHasher) {
        // Nothing when no brain leads an animal, so worlds without them hash as before.
        if self.held.is_empty() {
            return;
        }
        h.u64(self.held.len() as u64);
        for k in &self.held {
            h.u32(k.id);
            for v in k.mind.memory {
                h.f32(v);
            }
            h.u8(k.doing as u8);
            h.u8(k.lying as u8);
            h.u64(k.retry_at.to_bits());
        }
    }
}

/// Whether `hunter` takes `prey` at all: plant-eaters in its range of prey weights, never
/// other hunters or birds of the sky.
pub fn hunts(hunter: Species, prey: &Animal) -> bool {
    let t = hunter.traits();
    let kg = prey.mass();
    t.meat > 0.0
        && kg >= t.prey_kg.0
        && kg <= t.prey_kg.1
        && !prey.species.is_hunter()
        && !prey.species.soars()
}

fn dist(a: &Animal, b: &Animal) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

/// How close two animals came over the last step, each moving in a straight line from where
/// it was (`a0`, `b0`) to where it is, m.
pub fn closest(a0: (f32, f32), a1: (f32, f32), b0: (f32, f32), b1: (f32, f32)) -> f32 {
    let (ax, ay) = (a0.0 - b0.0, a0.1 - b0.1);
    let (bx, by) = (a1.0 - b1.0, a1.1 - b1.1);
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

/// What an animal is doing, as others and the record see it, from what it chose and how fast
/// its body goes.
fn doing_from(o: &Out, speed: f32, legs: &Locomotion, eats_meat: bool, at_meat: bool) -> Doing {
    if o.lie && speed < 0.3 {
        Doing::Resting
    } else if speed > legs.trot.map_or(legs.walk.1, |t| t.1) {
        if eats_meat {
            Doing::Chasing
        } else {
            Doing::Fleeing
        }
    } else if o.drink && speed < 0.5 {
        Doing::Drinking
    } else if o.feed && at_meat {
        Doing::Eating
    } else if o.feed && speed <= legs.walk.1 {
        Doing::Feeding
    } else if speed > 0.3 {
        Doing::Walking
    } else {
        Doing::Resting
    }
}

/// An hour of life for every animal that lives by a brain. Deaths go into `dead` (the hour's
/// end turns them into carcasses); animals that walk out over the edge are gone at once.
pub(super) fn hour(
    a: &mut Animals,
    h: &Hour,
    p: &mut Plants,
    rng: &mut Rng,
    touched: &mut Vec<usize>,
    dead: &mut Vec<(u32, Cause)>,
) {
    if !a.minds.any() {
        return;
    }
    // Each brain-led animal has its own mind; the minds of animals gone go with them.
    {
        let Animals { list, minds, .. } = &mut *a;
        let mut held = Vec::with_capacity(list.len());
        let mut old = std::mem::take(&mut minds.held).into_iter().peekable();
        for an in list.iter().filter(|an| minds.drives(an.species)) {
            while old.peek().is_some_and(|k| k.id < an.id) {
                old.next();
            }
            match old.peek() {
                Some(k) if k.id == an.id => held.push(old.next().unwrap()),
                _ => held.push(Held {
                    id: an.id,
                    mind: Mind::from_core(minds.core(an.species)),
                    doing: Doing::Walking,
                    lying: false,
                    retry_at: 0.0,
                }),
            }
        }
        minds.held = held;
    }
    if a.minds.held.is_empty() {
        return;
    }
    if a.minds.water_month != h.month as u32 {
        a.minds.nearest_water = think::nearest_water(h.land, h.month);
        a.minds.water_month = h.month as u32;
    }

    let side = h.side_m();
    let temp = temp_at(h.weather, h.hour);
    let month_share = (h.day % DAYS_PER_MONTH) as f32 / DAYS_PER_MONTH as f32;
    let snow_at = |i: usize| h.weather.snow.get(i).map_or(0.0, |&mm| snow_depth_m(mm));
    let ground = |x: f32, y: f32| ground_at(h.land, &h.weather.snow, h.month, h.cell(x, y));
    let start_s = (h.day as f64 * 24.0 + h.hour as f64) * 3600.0;
    let mut clock = 0.0f32;

    // Index into the list of each brain-led animal, and its body this hour.
    let led: Vec<usize> = (0..a.list.len())
        .filter(|&k| a.minds.drives(a.list[k].species))
        .collect();
    let legs: Vec<Locomotion> = led
        .iter()
        .map(|&k| Locomotion::sized(a.list[k].species, a.list[k].mass_share()))
        .collect();
    let mut bodies: Vec<Body> = led
        .iter()
        .map(|&k| {
            let an = &a.list[k];
            Body {
                x: an.x,
                y: an.y,
                dir: an.dir,
                speed: an.speed,
                spent_m: an.spent_m,
            }
        })
        .collect();
    let from: Vec<(f32, f32)> = led.iter().map(|&k| (a.list[k].x, a.list[k].y)).collect();
    let mut walked = vec![0.0f64; led.len()];
    let mut gone = vec![false; led.len()];
    let mut out_of = vec![false; led.len()];
    let mut input = [0.0f32; INPUTS];
    let food_seen = FoodSeen::default();
    let is_dead = |dead: &[(u32, Cause)], id: u32| dead.iter().any(|d| d.0 == id);

    while clock < HOUR_S {
        // Who could meet a hunter or prey soon.
        let close = led.iter().enumerate().any(|(j, &k)| {
            !gone[j]
                && a.list.iter().any(|o| {
                    let me = &a.list[k];
                    o.id != me.id
                        && (hunts(me.species, o) || hunts(o.species, me))
                        && dist(me, o) < NEAR_M
                })
        });
        let dt = if close { FINE_S } else { STEP_S }.min(HOUR_S - clock);
        let hours = dt / 3600.0;
        let now = start_s + clock as f64;

        // Everyone senses first, from where things stand now; then everyone acts.
        let inputs: Vec<Option<[f32; INPUTS]>> = {
            let at = Around {
                land: h.land,
                plants: p,
                weather: h.weather,
                nearest_water: &a.minds.nearest_water,
                month: h.month,
                month_share,
                hour: h.hour,
                temp,
                food: Some(&food_seen),
            };
            let others: Vec<Other> = a
                .list
                .iter()
                .filter(|o| !is_dead(dead, o.id))
                .map(|o| Other {
                    a: o,
                    lying: match a.minds.doing(o.id) {
                        Some(d) => d == Doing::Resting,
                        None => a.doing_of(o) == Doing::Resting,
                    },
                })
                .collect();
            let meat: Vec<Meat> = a
                .carcasses
                .iter()
                .filter(|c| !c.cached)
                .map(|c| Meat {
                    x: c.x,
                    y: c.y,
                    kg: c.meat_kg,
                })
                .collect();
            let mut inputs = Vec::with_capacity(led.len());
            for (j, &k) in led.iter().enumerate() {
                if gone[j] || is_dead(dead, a.list[k].id) {
                    inputs.push(None);
                    continue;
                }
                think::encode(&mut input, &at, &a.list[k], &legs[j], &others, &meat);
                inputs.push(Some(input));
            }
            inputs
        };
        let outs: Vec<Option<Out>> = inputs
            .into_iter()
            .enumerate()
            .map(|(j, inp)| {
                inp.map(|inp| {
                    let id = a.list[led[j]].id;
                    let hk = a.minds.held.binary_search_by_key(&id, |x| x.id).unwrap();
                    a.minds.held[hk].mind.step(&inp)
                })
            })
            .collect();

        let before: Vec<(f32, f32)> = bodies.iter().map(|b| (b.x, b.y)).collect();
        for (j, o) in outs.into_iter().enumerate() {
            let Some(o) = o else { continue };
            let k = led[j];
            let l = legs[j];
            let id = a.list[k].id;
            let s = a.list[k].species;
            let t = s.traits();
            let was = bodies[j];
            let e = bodies[j].act(&l, &o.intent(was.dir), dt, &ground);
            // Ground it cannot stand on stops it at its edge; past the map's edge is the
            // country beyond, open to it.
            let took = think::stride(
                (was.x, was.y),
                (bodies[j].x, bodies[j].y),
                h.cell_m,
                |x, y| {
                    x >= 0.0
                        && y >= 0.0
                        && x < side
                        && y < side
                        && h.cell(x, y) != h.cell(was.x, was.y)
                        && !walkable(h.land, s, h.cell(x, y), h.month)
                },
            );
            if took < 1.0 {
                let b = bodies[j];
                bodies[j] = Body {
                    x: was.x + (b.x - was.x) * took,
                    y: was.y + (b.y - was.y) * took,
                    speed: 0.0,
                    ..b
                };
            }
            let b = bodies[j];
            if b.x < 0.0 || b.y < 0.0 || b.x >= side || b.y >= side {
                // Over the edge and into the country beyond.
                gone[j] = true;
                out_of[j] = true;
                continue;
            }
            // On milk while its mother is fit to give it: she pays for its food and water.
            let milk = {
                let an = &a.list[k];
                an.suckling()
                    && an.mother != u32::MAX
                    && a.animal(an.mother).is_some_and(|m| m.condition() > 0.2)
            };
            let an = &mut a.list[k];
            {
                // A step cut short costs its share.
                let (dx, dy) = (b.x - was.x, b.y - was.y);
                walked[j] += (dx * dx + dy * dy).sqrt() as f64;
                an.energy -= took * (e.joules - l.stand_w_kg * l.kg * dt).max(0.0) / l.day_j;
            }
            let b = bodies[j];
            (an.x, an.y, an.dir, an.speed, an.spent_m) = (b.x, b.y, b.dir, b.speed, b.spent_m);
            let i = h.cell(an.x, an.y);
            let lie = o.lie && b.speed < 0.3;
            let feeding = o.feed && b.speed <= l.walk.1;
            let drink = o.drink && b.speed < 0.5;
            let mut at_meat = false;
            if feeding && !milk {
                let mut got = if lie {
                    0.0
                } else {
                    food_seen.eaten(i);
                    feed(
                        p,
                        &mut a.fields,
                        an,
                        i,
                        h.cell_m,
                        hours,
                        1.0,
                        snow_at(i),
                        touched,
                    )
                };
                if (t.meat > 0.0 || t.carrion_h > 0)
                    && let Some(c) = a.carcasses.iter_mut().find(|c| {
                        !c.cached
                            && c.meat_kg > 0.0
                            && (c.x - an.x).abs() + (c.y - an.y).abs() < EAT_M * 1.4
                    })
                {
                    let take = meal_kg(an, hours).min(c.meat_kg);
                    c.meat_kg -= take;
                    got += take / an.daily_kg() as f32;
                    at_meat = true;
                }
                an.energy += got;
                an.water = (an.water + water_from(t, p, i, got)).min(t.dies_dry_days as f32);
            }
            if drink && think::by_water(h.land, i, h.month) {
                // A full drink takes about a minute.
                an.water =
                    (an.water + t.dies_dry_days as f32 * dt / 60.0).min(t.dies_dry_days as f32);
            }
            let effort = if lie {
                0.7
            } else if b.speed > l.trot.map_or(l.walk.1, |tr| tr.1) {
                2.5
            } else if b.speed > l.walk.1 {
                1.8
            } else if b.speed > 0.3 {
                1.2
            } else {
                1.0
            };
            if !milk {
                let carrying = if an.carrying as f64 > t.gestation_days * 0.66 {
                    1.15
                } else {
                    1.0
                };
                an.energy -= upkeep_days(lie, hours) * carrying;
                an.water -= water_loss_days(effort, heat_load(t, temp), hours);
            }
            an.tired = tire(t, an.tired, lie, effort, hours);
            let hk = a.minds.held.binary_search_by_key(&id, |x| x.id).unwrap();
            a.minds.held[hk].lying = lie;
            a.minds.held[hk].doing = doing_from(&o, b.speed, &l, t.flesh() >= 0.5, at_meat);
        }

        // Hunters whose bodies reach prey try to bring it down.
        for (j, &hk) in led.iter().enumerate() {
            let hunter = &a.list[hk];
            let hs = hunter.species;
            if gone[j] || hs.traits().meat <= 0.0 || is_dead(dead, hunter.id) {
                continue;
            }
            let held = a
                .minds
                .held
                .binary_search_by_key(&hunter.id, |x| x.id)
                .unwrap();
            if now < a.minds.held[held].retry_at {
                continue;
            }
            // Prey that moved this step moved in a straight line from where it was; others
            // stood where they are.
            let path = |k: usize| -> ((f32, f32), (f32, f32)) {
                let at = (a.list[k].x, a.list[k].y);
                match led.iter().position(|&x| x == k) {
                    Some(q) => (before[q], at),
                    None => (at, at),
                }
            };
            let (h0, h1) = path(hk);
            let target = (0..a.list.len())
                .filter(|&q| {
                    q != hk
                        && !is_dead(dead, a.list[q].id)
                        && hunts(hs, &a.list[q])
                        && !led.iter().position(|&x| x == q).is_some_and(|x| gone[x])
                })
                .map(|q| {
                    let (p0, p1) = path(q);
                    (closest(h0, h1, p0, p1), q)
                })
                .filter(|&(d, _)| d <= CONTACT_M)
                .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            let Some((_, q)) = target else { continue };
            let prey = &a.list[q];
            // Every hunter of its kind at the prey pulls together.
            let pack_kg: f64 = a
                .list
                .iter()
                .filter(|o| o.species == hs && dist(o, prey) <= CONTACT_M * 2.0)
                .map(|o| o.mass())
                .sum();
            let pt = prey.traits();
            let around = a
                .list
                .iter()
                .filter(|o| o.species == prey.species && dist(o, prey) <= HERD_M)
                .count();
            let mut odds = fights_back(pt, prey.mass(), pack_kg);
            let flat_out = (prey.speed / Locomotion::sized(prey.species, prey.mass_share()).top())
                .clamp(0.0, 1.0);
            odds *= 1.0 - DODGE * (flat_out * flat_out) as f64;
            if herd_stands(pt, around) {
                odds *= 1.0 - 0.8 * pt.defence;
            }
            let odds = odds.clamp(0.02, 0.9);
            if (rng.below(1_000_000) as f64) < odds * 1_000_000.0 {
                dead.push((prey.id, Cause::Killed(hs)));
            } else {
                a.minds.held[held].retry_at = now + RETRY_S as f64;
            }
        }
        clock += dt;
    }

    // The hour's traces: dung where it ends up, seed passed, the ground it trod.
    let cell_m2 = (h.cell_m * h.cell_m) as f64;
    for (j, &k) in led.iter().enumerate() {
        if gone[j] {
            continue;
        }
        let an = &mut a.list[k];
        let t = an.traits();
        let i = h.cell(an.x, an.y);
        let n_eaten = t.plant_share() * PLANT_N + t.flesh() * MEAT_N;
        p.enrich(
            i,
            an.daily_kg() * n_eaten * EXCRETED * 1000.0 / 24.0 / cell_m2,
        );
        pass_seed(an, p, i);
        if !h.land.is_sea(i) {
            let fi = h.cell(from[j].0, from[j].1);
            p.tread(
                fi,
                walked[j].max(SHUFFLE_M) * hoofprints_m2(an.mass()),
                cell_m2,
            );
        }
    }
    // Groups stand where their members are.
    for g in a.groups.iter_mut() {
        if !a.minds.drives(g.species) {
            continue;
        }
        let mut mid = (0.0f32, 0.0f32, 0u32);
        let mut first: Option<Doing> = None;
        for (j, &k) in led.iter().enumerate() {
            let an = &a.list[k];
            if an.group == g.id && !gone[j] {
                mid = (mid.0 + an.x, mid.1 + an.y, mid.2 + 1);
                first = first.or(a.minds.doing(an.id));
            }
        }
        if mid.2 > 0 {
            g.x = mid.0 / mid.2 as f32;
            g.y = mid.1 / mid.2 as f32;
        }
        g.doing = first.unwrap_or(Doing::Leaving);
        g.target = Target::None;
        g.goal = None;
    }
    // Those that walked out over the edge.
    let mut left: Vec<usize> = led
        .iter()
        .enumerate()
        .filter(|&(j, _)| out_of[j])
        .map(|(_, &k)| k)
        .collect();
    left.sort_unstable();
    for k in left.into_iter().rev() {
        let an = a.list.remove(k);
        for o in a.list.iter_mut() {
            if o.mother == an.id {
                o.mother = u32::MAX;
            }
        }
        a.went[an.species as usize] += 1;
        a.events.push(AnimalEvent::Left {
            species: an.species,
            count: 1,
            cell: h.cell(an.x, an.y) as u32,
        });
    }
}
