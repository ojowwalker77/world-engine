//! The arena: a handful of animals of one kind, each driven by its own brain, living on a
//! frozen world for a few days. What they sense, how their bodies move, what they eat and drink
//! and what that costs them are the world's own rules (`we_world::life::animals`); the arena
//! only runs them at a finer step (seconds, not the world's hour) and keeps score.
//!
//! The score is only how well they lived: days alive, and for those alive at the end, the food
//! and water they carry. Nothing scores where they went, who they stood near or what they did.

use we_world::life::animals::body::{Body, Locomotion};
use we_world::life::animals::brain::{
    self, GROUND, INPUTS, KIND, Mind, NEIGHBOURS, Out, PER_NEIGHBOUR,
};
use we_world::life::animals::senses::{self, Senses};
use we_world::life::animals::{
    self as an, Animal, Animals, Doing, Sex, Species, drinkable, feed, ground_at, heat_load,
    temp_at, tire, upkeep_days, walkable, water_from, water_loss_days,
};
use we_world::life::plants::{FULL, Layer, Plants};

use crate::Rng;
use crate::world::Frozen;

/// How a run is set up.
#[derive(Clone, Debug)]
pub struct Setup {
    pub species: Species,
    pub count: usize,
    pub days: f32,
    /// Seconds between choices.
    pub step_s: f32,
    /// Hour of the day the run starts.
    pub start_hour: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            species: Species::Zebra,
            count: 20,
            days: 3.0,
            step_s: 10.0,
            start_hour: 6,
        }
    }
}

/// What drives the animals.
#[derive(Clone, Copy)]
pub enum Driver<'a> {
    /// Every animal starts with its own copy of these weights.
    Brain(&'a [f32]),
    /// Never moves, eats or drinks: the floor any brain has to beat.
    Still,
}

/// What came of a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Mean score per animal: days alive, plus half its food and water stores if alive at the end.
    pub score: f64,
    pub alive_end: u32,
    pub died_thirst: u32,
    pub died_hunger: u32,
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
    /// Sum and count of nearest-neighbour distances, sampled each minute.
    pub nn_m: f64,
    pub nn_n: u32,
    /// Animal-seconds standing, walking, trotting, galloping.
    pub gait_s: [f64; 4],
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
    /// Mean distance to the nearest other, m.
    pub fn nearest_m(&self) -> f64 {
        self.nn_m / self.nn_n.max(1) as f64
    }
}

struct One {
    a: Animal,
    body: Body,
    mind: Option<Mind>,
    alive: bool,
    drinking: bool,
    lying: bool,
    /// Clock time of its last sip, s.
    last_drink_s: f32,
}

/// Run one arena life: `seed` places the animals and sets their starting state.
pub fn run(world: &Frozen, setup: &Setup, driver: Driver, seed: u64) -> Outcome {
    let mut rng = Rng::new(seed);
    let land = &world.land;
    let n = land.size();
    let cell_m = land.config.cell_m as f32;
    let side = n as f32 * cell_m;
    let month = world.month;
    let s = setup.species;
    let t = s.traits();
    let mut plants: Plants = world.plants.clone();
    let mut fields = world.fields.clone();
    let none = Animals::default();
    let cell = |x: f32, y: f32| -> usize {
        let cx = ((x / cell_m) as usize).min(n - 1);
        let cy = ((y / cell_m) as usize).min(n - 1);
        cy * n + cx
    };

    // Arrive scattered along the edges, each facing into the land.
    let mut herd: Vec<One> = Vec::with_capacity(setup.count);
    let mut tries = 0;
    while herd.len() < setup.count && tries < 100_000 {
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
        let a = Animal {
            id: herd.len() as u32,
            species: s,
            sex: if rng.below(2) == 0 {
                Sex::Female
            } else {
                Sex::Male
            },
            age_days: (t.grown_years * 365.0) as u32 + rng.below(5 * 365) as u32,
            group: herd.len() as u32,
            mother: u32::MAX,
            x,
            y,
            dir: (1.0, 0.0),
            speed: 0.0,
            spent_m: 0.0,
            energy: t.store_days as f32 * (0.4 + 0.3 * rng.unit()),
            water: t.dies_dry_days as f32 * (0.3 + 0.3 * rng.unit()),
            tired: t.rest_h as f32 * 0.5 * rng.unit(),
            carrying: 0,
            last_birth: u32::MAX,
            gut: Default::default(),
            spent_m: 0.0,
        };
        let inward = (side * 0.5 - x, side * 0.5 - y);
        herd.push(One {
            body: Body::new(x, y, inward),
            a,
            mind: match driver {
                Driver::Brain(w) => Some(Mind::from_core(w)),
                Driver::Still => None,
            },
            alive: true,
            drinking: false,
            lying: false,
            last_drink_s: f32::MIN,
        });
    }

    let steps = (setup.days * 86_400.0 / setup.step_s) as u64;
    let hours = setup.step_s / 3600.0;
    let mut out = Outcome::default();
    let mut touched = Vec::new();
    let mut input = [0.0f32; INPUTS];
    let per_minute = (60.0 / setup.step_s).max(1.0) as u64;
    for step in 0..steps {
        let clock_s = setup.start_hour as f32 * 3600.0 + step as f32 * setup.step_s;
        let hour = (clock_s / 3600.0) as u32 % 24;
        let light = senses::daylight(hour);
        let temp = temp_at(&world.weather, hour);
        let heat = heat_load(t, temp);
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
                if !herd[k].alive {
                    continue;
                }
                if herd[k].mind.is_none() {
                    continue;
                }
                encode(&mut input, world, &sn, &herd, k, light, temp, cell_m, month);
                let o = herd[k].mind.as_mut().map(|m| m.step(&input));
                outs[k] = o;
            }
        }
        for (k, o) in outs.into_iter().enumerate() {
            let one = &mut herd[k];
            if !one.alive {
                continue;
            }
            let l = Locomotion::sized(s, one.a.mass_share());
            let (feeding, drink, lie) = match o {
                Some(o) => {
                    let intent = o.intent(one.body.dir);
                    let before = one.body;
                    let e = one.body.act(&l, &intent, setup.step_s, &|x, y| {
                        ground_at(land, month, cell(x, y))
                    });
                    let inside = one.body.x >= 0.0
                        && one.body.y >= 0.0
                        && one.body.x < side
                        && one.body.y < side;
                    if !inside || !walkable(land, s, cell(one.body.x, one.body.y), month) {
                        // Ground it cannot stand on stops it where it was.
                        one.body = Body {
                            speed: 0.0,
                            ..before
                        };
                    } else {
                        let (dx, dy) = (one.body.x - before.x, one.body.y - before.y);
                        out.metres += (dx * dx + dy * dy).sqrt() as f64;
                    }
                    let moved = (e.joules - l.stand_w_kg * l.kg * setup.step_s).max(0.0) / l.day_j;
                    one.a.energy -= moved;
                    let slow = one.body.speed <= l.walk.1;
                    (
                        o.feed && !o.lie && slow,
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
            let i = cell(one.a.x, one.a.y);
            if feeding {
                let got = feed(
                    &mut plants,
                    &mut fields,
                    &mut one.a,
                    i,
                    cell_m,
                    hours,
                    1.0,
                    &mut touched,
                );
                one.a.energy += got;
                one.a.water =
                    (one.a.water + water_from(t, &plants, i, got)).min(t.dies_dry_days as f32);
                if light >= 1.0 {
                    out.day_feed_s += setup.step_s as f64;
                }
            }
            let at_water = drink && near_water(land, i, n, month);
            if at_water {
                // A drink counts when it starts after an hour or more away from water.
                if !one.drinking && clock_s - one.last_drink_s >= 3600.0 {
                    out.drinks += 1;
                }
                one.last_drink_s = clock_s;
                // A full drink takes about a minute.
                one.a.water = (one.a.water + t.dies_dry_days as f32 * setup.step_s / 60.0)
                    .min(t.dies_dry_days as f32);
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

            out.alive_s += setup.step_s as f64;
            let gait = if one.body.speed < 0.3 {
                0
            } else if one.body.speed <= l.walk.1 {
                1
            } else if one.body.speed <= l.trot.map_or(l.walk.1, |tr| tr.1) {
                2
            } else {
                3
            };
            out.gait_s[gait] += setup.step_s as f64;
            if light >= 1.0 {
                out.day_s += setup.step_s as f64;
            }
            if (11..15).contains(&hour) {
                out.midday_s += setup.step_s as f64;
                if lie {
                    out.midday_lie_s += setup.step_s as f64;
                }
            }
            if one.a.water <= 0.0 {
                one.alive = false;
                out.died_thirst += 1;
            } else if one.a.energy <= 0.0 {
                one.alive = false;
                out.died_hunger += 1;
            }
        }
        if step % per_minute == 0 {
            for k in 0..herd.len() {
                if !herd[k].alive {
                    continue;
                }
                let mut best = f32::MAX;
                for j in 0..herd.len() {
                    if j != k && herd[j].alive {
                        let d = dist(&herd[k].a, &herd[j].a);
                        best = best.min(d);
                    }
                }
                if best < f32::MAX {
                    out.nn_m += best as f64;
                    out.nn_n += 1;
                }
            }
        }
    }
    let mut total = out.alive_s / 86_400.0;
    for one in &herd {
        if one.alive {
            out.alive_end += 1;
            let stores = one.a.condition() + (one.a.water / t.dies_dry_days as f32).clamp(0.0, 1.0);
            // Up to half a day more for carrying full stores of food and water.
            total += 0.25 * stores as f64;
        }
    }
    out.score = total / herd.len().max(1) as f64;
    out
}

fn dist(a: &Animal, b: &Animal) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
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

/// Food on a cell as a number about 0..1.
fn food_at(p: &Plants, i: usize, reach_m: f64) -> f32 {
    let (graze, browse) = an::forage_kg_m2(p, i, reach_m);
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

    // Others it can see, nearest first.
    let mut seen: Vec<(f32, usize)> = Vec::new();
    for (j, o) in herd.iter().enumerate() {
        if j == k || !o.alive {
            continue;
        }
        let d = dist(me, &o.a);
        if d > sight {
            continue;
        }
        let doing = if o.lying {
            Doing::Resting
        } else {
            Doing::Walking
        };
        let tall = senses::profile_m(o.a.species, o.a.mass_share(), doing);
        if sn.view(me.x, me.y, eye, o.a.x, o.a.y, tall) < 0.3 {
            continue;
        }
        seen.push((d, j));
    }
    seen.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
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
    let reach = t.reach_m;
    g[0] = food_at(sn.plants, here, reach);
    let r = 20.0;
    let around = [
        (facing.0, facing.1),
        (facing.1, -facing.0),
        (-facing.1, facing.0),
        (-facing.0, -facing.1),
    ];
    for (q, (dx, dy)) in around.iter().enumerate() {
        g[1 + q] = food_at(sn.plants, cell(me.x + dx * r, me.y + dy * r), reach);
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
    let l = Locomotion::sized(me.species, share);
    let b = &mut input[b0..b0 + brain::BODY];
    b[0] = me.hunger();
    b[1] = me.thirst();
    b[2] = me.sleepy().min(2.0) * 0.5;
    b[3] = heat_load(t, temp);
    b[4] = me.condition();
    b[5] = me.speed / l.top().max(0.1);
    // Breath left: full until bodies carry stamina.
    b[6] = 1.0;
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
