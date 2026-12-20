//! A person's brain: a small learned net that reads what a person senses and chooses where to
//! go and what to do there.
//!
//! Nothing in here knows what is good for a person. The net reads a fixed list of numbers
//! ([`INPUTS`]: how its body feels and what it carries, what is on the ground where it stands,
//! how far it is to the nearest water, berries, fishing shore, dead wood, fire, shelter, store,
//! field and other person, the light, the season, the weather, the people around it, and its own
//! temperament) and gives back a choice ([`Choice`]): one place to head for ([`Go`]) and one
//! thing to do once there ([`Task`]). What those choices are worth is found only by living with
//! them: the weights come from training runs where the people who stay alive pass theirs on.
//!
//! A choice lasts one step of a quarter of an hour or so: long enough to walk across the
//! valley. Choosing a place, not a heading, keeps the steps that long; how to get there is the
//! body's (it takes the shortest way over walkable ground).
//!
//! Shape: inputs and the carried memory feed one layer of [`HIDDEN`] units; the hidden layer
//! feeds the outputs and the next step's memory ([`MEMORY`] numbers). About 3,100 weights.
//! One brain per people: every person starts with their own copy of it, and their temperament
//! (from their genes) is part of what it reads, so two people with one brain still choose
//! differently.
//!
//! Determinism: only `+ - * /` (the squashing is x / (1 + |x|)), summed in a fixed order.

/// Numbers about its own body: hunger, thirst, cold, heat, sleepiness, wet, full, weak, how far
/// the core has fallen, food carried, wood carried.
pub const BODY: usize = 11;
/// Numbers about where it stands: berries, fish within a cast, dead wood, water to drink, a
/// fire, a roof, a store, a field, others here.
pub const HERE: usize = 9;
/// Places it can head for, besides staying here.
pub const PLACES: usize = 9;
/// Numbers per place: how far, and how much is there.
pub const PER_PLACE: usize = 2;
/// Light now, length of the day, and the season as two waves.
pub const TIME: usize = 4;
/// Air, wind, rain, snow.
pub const WEATHER: usize = 4;
/// How far the nearest other person is, and how hungry the people near it are.
pub const OTHERS: usize = 2;
/// Temperament, from the genes: boldness, curiosity, sociability, diligence, empathy, temper,
/// patience (`we_genes::traits`), each -1..1.
pub const TEMPERAMENT: usize = 7;
/// Everything the senses give, before memory.
pub const INPUTS: usize = BODY + HERE + PLACES * PER_PLACE + TIME + WEATHER + OTHERS + TEMPERAMENT;
/// Numbers a brain carries from one step to the next.
pub const MEMORY: usize = 8;
/// Units in the hidden layer.
pub const HIDDEN: usize = 32;
/// Things it can do.
pub const TASKS: usize = 12;
/// Outputs: a score per place (and staying), a score per task, and whether to hurry.
pub const OUTPUTS: usize = 1 + PLACES + TASKS + 1;

const IN: usize = INPUTS + MEMORY;
const W_IN: usize = IN * HIDDEN;
const W_OUT: usize = HIDDEN * (OUTPUTS + MEMORY);
/// Weights in one brain.
pub const WEIGHTS: usize = W_IN + HIDDEN + W_OUT + OUTPUTS + MEMORY;

const _SMALL: () = assert!(WEIGHTS < 4_000, "a brain stays small");

/// Where to head.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Go {
    Here,
    /// The nearest ground beside water fit to drink.
    Water,
    /// The nearest ripe berries.
    Berries,
    /// The nearest shore with fish within a cast.
    Shore,
    /// The nearest dead wood worth picking up.
    Wood,
    /// The nearest fire, or wood laid for one.
    Fire,
    /// The nearest roof, built or begun.
    Shelter,
    /// The nearest store of food.
    Store,
    /// The nearest sown field.
    Field,
    /// The nearest other person.
    Person,
}

/// Places in output order.
pub const GOES: [Go; 1 + PLACES] = [
    Go::Here,
    Go::Water,
    Go::Berries,
    Go::Shore,
    Go::Wood,
    Go::Fire,
    Go::Shelter,
    Go::Store,
    Go::Field,
    Go::Person,
];

/// What to do once there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Task {
    /// Lie down to sleep.
    Sleep,
    /// Lie down awake.
    Rest,
    /// Eat from what it carries, or from a store here.
    Eat,
    /// Drink, if there is water beside it.
    Drink,
    /// Pick berries here.
    Pick,
    /// Fish from here.
    Fish,
    /// Pick up dead wood here.
    Gather,
    /// Light a fire here, or put the wood it carries on one.
    Fire,
    /// Work on a roof here, with the wood it carries.
    Build,
    /// Put down the food and wood it carries: food into a store, wood on the pile.
    Drop,
    /// Take food from a store here.
    Take,
    /// Work the ground here: sow it in spring, reap it when ripe.
    Farm,
}

/// Tasks in output order.
pub const TASK_LIST: [Task; TASKS] = [
    Task::Sleep,
    Task::Rest,
    Task::Eat,
    Task::Drink,
    Task::Pick,
    Task::Fish,
    Task::Gather,
    Task::Fire,
    Task::Build,
    Task::Drop,
    Task::Take,
    Task::Farm,
];

impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Task::Sleep => "sleep",
            Task::Rest => "rest",
            Task::Eat => "eat",
            Task::Drink => "drink",
            Task::Pick => "pick berries",
            Task::Fish => "fish",
            Task::Gather => "gather wood",
            Task::Fire => "tend fire",
            Task::Build => "build",
            Task::Drop => "put down",
            Task::Take => "take from store",
            Task::Farm => "farm",
        }
    }
}

/// What a brain chose for this step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub go: Go,
    pub task: Task,
    /// Run rather than walk.
    pub hurry: bool,
}

/// Squash a number into -1..1 with only `+ - * /`.
#[inline]
pub fn squash(x: f32) -> f32 {
    x / (1.0 + x.abs())
}

/// One person's brain: their own copy of the weights and what they carry between steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Mind {
    pub weights: Vec<f32>,
    pub memory: [f32; MEMORY],
}

impl Mind {
    /// A fresh mind with a copy of `core`'s weights.
    pub fn from_core(core: &[f32]) -> Mind {
        assert_eq!(
            core.len(),
            WEIGHTS,
            "a person's brain has {WEIGHTS} weights"
        );
        Mind {
            weights: core.to_vec(),
            memory: [0.0; MEMORY],
        }
    }

    /// One step: `input` is the [`INPUTS`] numbers from the senses.
    pub fn step(&mut self, input: &[f32; INPUTS]) -> Choice {
        let (c, memory) = think(&self.weights, input, &self.memory);
        self.memory = memory;
        c
    }
}

/// Index of the highest of `ys`, ties to the first.
fn best(ys: &[f32]) -> usize {
    let mut b = 0;
    for k in 1..ys.len() {
        if ys[k] > ys[b] {
            b = k;
        }
    }
    b
}

/// The forward pass on bare weights.
pub fn think(w: &[f32], input: &[f32; INPUTS], memory: &[f32; MEMORY]) -> (Choice, [f32; MEMORY]) {
    debug_assert_eq!(w.len(), WEIGHTS);
    let mut x = [0.0f32; IN];
    x[..INPUTS].copy_from_slice(input);
    x[INPUTS..].copy_from_slice(memory);
    let (w_in, rest) = w.split_at(W_IN);
    let (b_h, rest) = rest.split_at(HIDDEN);
    let (w_out, b_out) = rest.split_at(W_OUT);
    let mut h = [0.0f32; HIDDEN];
    for (j, hj) in h.iter_mut().enumerate() {
        let row = &w_in[j * IN..(j + 1) * IN];
        let mut s = b_h[j];
        for k in 0..IN {
            s += row[k] * x[k];
        }
        *hj = squash(s);
    }
    let mut y = [0.0f32; OUTPUTS + MEMORY];
    for (o, yo) in y.iter_mut().enumerate() {
        let row = &w_out[o * HIDDEN..(o + 1) * HIDDEN];
        let mut s = b_out[o];
        for k in 0..HIDDEN {
            s += row[k] * h[k];
        }
        *yo = s;
    }
    let go = GOES[best(&y[..1 + PLACES])];
    let task = TASK_LIST[best(&y[1 + PLACES..1 + PLACES + TASKS])];
    let c = Choice {
        go,
        task,
        hurry: y[OUTPUTS - 1] > 0.0,
    };
    let mut mem = [0.0f32; MEMORY];
    for (k, m) in mem.iter_mut().enumerate() {
        *m = squash(y[OUTPUTS + k]);
    }
    (c, mem)
}

/// Weights as bytes: little-endian f32s, in [`think`]'s order.
pub fn to_bytes(w: &[f32]) -> Vec<u8> {
    w.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Weights from bytes written by [`to_bytes`].
pub fn from_bytes(b: &[u8]) -> Option<Vec<f32>> {
    if b.len() != WEIGHTS * 4 {
        return None;
    }
    let (chunks, _) = b.as_chunks::<4>();
    Some(chunks.iter().map(|c| f32::from_le_bytes(*c)).collect())
}

/// A wave over the year like a cosine, with only `+ - * /`: 1 at `phase` 0, -1 at 0.5, made of
/// two parabolas (within 6% of the cosine).
pub fn year_wave(phase: f32) -> f32 {
    let u = phase - (phase as i64) as f32;
    let u = if u < 0.0 { u + 1.0 } else { u };
    // A sine-like hump on 0..0.5 and its mirror, shifted a quarter to start at the top.
    let s = (u + 0.25) - ((u + 0.25) as i64) as f32;
    if s < 0.5 {
        16.0 * s * (0.5 - s)
    } else {
        -16.0 * (s - 0.5) * (1.0 - s)
    }
}

/// Hours of daylight on `day` of a 360-day year (0 = 1 January) at `latitude` degrees north.
/// Midsummer is day 170; the swing grows with latitude, as the sun's does: about 6.5 hours
/// either way at 61°N (Bergen has 19 hours of light at midsummer, 6 at midwinter).
pub fn day_length_h(latitude: f32, day: u32) -> f32 {
    let swing = (latitude.abs() / 61.0 * 6.5).min(11.5);
    let phase = (day as f32 - 170.0) / 360.0;
    12.0 + swing * year_wave(phase)
}

/// How light it is at `hour` (0..24) on a day `day_h` hours long, 0..1, with an hour of
/// twilight at each end.
pub fn light_at(hour: f32, day_h: f32) -> f32 {
    let from_noon = if hour > 12.0 {
        hour - 12.0
    } else {
        12.0 - hour
    };
    let edge = day_h / 2.0;
    ((edge + 0.5 - from_noon) / 1.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weights(seed: u32) -> Vec<f32> {
        let mut s = seed;
        (0..WEIGHTS)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect()
    }

    #[test]
    fn same_weights_and_senses_give_the_same_choice() {
        let w = weights(3);
        let mut input = [0.0f32; INPUTS];
        for (k, v) in input.iter_mut().enumerate() {
            *v = (k as f32 * 0.37) % 1.0 - 0.5;
        }
        let mut a = Mind::from_core(&w);
        let mut b = Mind::from_core(&w);
        for _ in 0..50 {
            assert_eq!(a.step(&input), b.step(&input));
        }
        assert_eq!(a.memory, b.memory);
    }

    #[test]
    fn weights_round_trip_through_bytes() {
        let w = weights(9);
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
        assert!(from_bytes(&[0; 8]).is_none());
    }

    #[test]
    fn the_year_wave_follows_a_cosine() {
        for k in 0..100 {
            let p = k as f32 / 100.0;
            let c = (p * std::f32::consts::TAU).cos();
            assert!(
                (year_wave(p) - c).abs() < 0.06,
                "{p}: {} vs {c}",
                year_wave(p)
            );
        }
    }

    #[test]
    fn long_days_in_summer_short_in_winter() {
        let mid_summer = day_length_h(61.0, 170);
        let mid_winter = day_length_h(61.0, 350);
        assert!((18.0..19.5).contains(&mid_summer), "{mid_summer}");
        assert!((5.0..6.5).contains(&mid_winter), "{mid_winter}");
        assert!((day_length_h(0.0, 10) - 12.0).abs() < 0.01);
        assert_eq!(light_at(12.0, 6.0), 1.0);
        assert_eq!(light_at(0.0, 6.0), 0.0);
    }
}
