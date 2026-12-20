//! A person's brain: a small learned net that reads what a person senses and chooses where to
//! go and what to do there.
//!
//! Nothing in here knows what is good for a person. The net reads a fixed list of numbers
//! ([`INPUTS`]: how its body feels and what it carries, what is on the ground where it stands,
//! how far it is to the nearest water, berries, fishing shore, dead wood, fire, shelter, store,
//! field and other person, the light, the season, the weather, the people around it, its own
//! temperament, and what the band has been asked to do and where) and gives back a choice ([`Choice`]): one place to head for ([`Go`]) and one
//! thing to do once there ([`Task`]). What those choices are worth is found only by living with
//! them: the weights come from training runs where the people who stay alive pass theirs on.
//!
//! A choice lasts one step of a quarter of an hour or so: long enough to walk across the
//! valley. Choosing a place, not a heading, keeps the steps that long; how to get there is the
//! body's (it takes the shortest way over walkable ground).
//!
//! An ask is only something a person senses, like the weather: what was asked (bring wood,
//! bring food, build a roof, sow) and how far away the asked spot is, which they can head for.
//! Whether they answer it, or go and eat, or warm themselves first, is the brain's choice.
//!
//! Shape: inputs and the carried memory feed one layer of [`HIDDEN`] units; the hidden layer
//! feeds the outputs and the next step's memory ([`MEMORY`] numbers). About 3,300 weights.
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
/// Kinds of ask: bring wood, bring food, build a roof, sow.
pub const ASK_KINDS: usize = 4;
/// What the band has been asked to do, if anything: bring wood, bring food, build a roof or
/// sow, each 0 or 1; how much of what was asked it carries (wood for wood or a roof, food for
/// food); and how far the asked spot is (1 = nothing asked, or no way there).
pub const ASK: usize = ASK_KINDS + 2;
/// The ask's numbers that also reach the choice straight, past the hidden layer: what was
/// asked and how much of it is in hand. An ask is heard as words, and words can turn a
/// choice at once; all of these are nought when nothing is asked.
pub const SKIP: usize = ASK_KINDS + 1;
/// Everything the senses give, before memory.
pub const INPUTS: usize =
    BODY + HERE + PLACES * PER_PLACE + TIME + WEATHER + OTHERS + TEMPERAMENT + ASK;
/// Numbers a brain carries from one step to the next.
pub const MEMORY: usize = 8;
/// Units in the hidden layer.
pub const HIDDEN: usize = 32;
/// Things it can do.
pub const TASKS: usize = 13;
/// Where it can head: staying here, each place, or the spot it was asked to work at.
pub const GO_COUNT: usize = 1 + PLACES + 1;
/// Outputs: a score per place to head for, a score per task, and whether to hurry.
pub const OUTPUTS: usize = GO_COUNT + TASKS + 1;

const IN: usize = INPUTS + MEMORY;
const W_IN: usize = IN * HIDDEN;
const W_OUT: usize = HIDDEN * (OUTPUTS + MEMORY);
/// The output for answering the ask.
const ANSWER: usize = GO_COUNT + TASKS - 1;
const _ANSWER_LAST: () = assert!(matches!(TASK_LIST[TASKS - 1], Task::Answer));
const _FIRE: () = assert!(matches!(TASK_LIST[7], Task::Fire));
/// Where the skip inputs start among the inputs.
const SKIP_FROM: usize = INPUTS - ASK;
const W_SKIP: usize = SKIP * OUTPUTS;
/// Weights in one brain: inputs to hidden, hidden biases, hidden to outputs, output biases,
/// then the ask's straight weights.
pub const WEIGHTS: usize = W_IN + HIDDEN + W_OUT + OUTPUTS + MEMORY + W_SKIP;

const _SMALL: () = assert!(WEIGHTS < 4_000, "a brain stays small");

/// Which weights carry the ask: those from the ask's numbers that are nought when nothing is
/// asked (what, and how much of it in hand) into the hidden layer, and their straight weights.
/// Training only these teaches a brain to answer asks and leaves everything it does when
/// nothing is asked exactly as it was (see `we-settlers --focus ask`).
pub fn ask_part() -> Vec<bool> {
    let mut part = vec![false; WEIGHTS];
    for j in 0..HIDDEN {
        for k in SKIP_FROM..SKIP_FROM + SKIP {
            part[j * IN + k] = true;
        }
    }
    for p in &mut part[WEIGHTS - W_SKIP..] {
        *p = true;
    }
    let out = W_IN + HIDDEN;
    for k in 0..HIDDEN {
        part[out + ANSWER * HIDDEN + k] = true;
    }
    part[out + W_OUT + ANSWER] = true;
    part
}

/// The whole output side of the brain: every weight from the hidden layer to the choices and
/// the memory, their biases and the ask's straight weights (see `we-settlers --focus out`).
/// What a person senses and how it is folded into the hidden layer stays as it was.
pub fn out_part() -> Vec<bool> {
    let mut part = vec![false; WEIGHTS];
    for p in &mut part[W_IN + HIDDEN..] {
        *p = true;
    }
    part
}

/// Which weights choose where to head and whether to tend a fire: the hidden layer into each
/// place's score and the fire task's, and their biases (see `we-settlers --focus go`).
pub fn go_part() -> Vec<bool> {
    let mut part = vec![false; WEIGHTS];
    let out = W_IN + HIDDEN;
    let fire = GO_COUNT + 7;
    for o in (0..GO_COUNT).chain([fire]) {
        for k in 0..HIDDEN {
            part[out + o * HIDDEN + k] = true;
        }
        part[out + W_OUT + o] = true;
    }
    part
}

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
    /// The spot the band was asked to work at (stays here if nothing is asked).
    Asked,
}

/// Places in output order.
pub const GOES: [Go; GO_COUNT] = [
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
    Go::Asked,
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
    /// Do what the band was asked, the way it is done: fetch wood and lay it at the asked
    /// spot, fish and bring the catch there, build there, sow there. Only open while something
    /// is asked; the body knows the chore (as it knows the way to the shore), the brain only
    /// chooses when to do it over eating, drinking, warming or sleeping.
    Answer,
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
    Task::Answer,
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
            Task::Answer => "answer the ask",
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
        self.step_with(input, &[0.0; OUTPUTS])
    }

    /// One step with a whim: `whim` is added to each output's score before the highest is
    /// taken, so a person who leans only a little one way sometimes goes the other. Draw it
    /// from the world's seeded stream (see [`whim`]) to keep a replay the same.
    pub fn step_with(&mut self, input: &[f32; INPUTS], whim: &[f32; OUTPUTS]) -> Choice {
        let (c, memory) = think(&self.weights, input, &self.memory, whim);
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
pub fn think(
    w: &[f32],
    input: &[f32; INPUTS],
    memory: &[f32; MEMORY],
    whim: &[f32; OUTPUTS],
) -> (Choice, [f32; MEMORY]) {
    debug_assert_eq!(w.len(), WEIGHTS);
    let mut x = [0.0f32; IN];
    x[..INPUTS].copy_from_slice(input);
    x[INPUTS..].copy_from_slice(memory);
    let (w_in, rest) = w.split_at(W_IN);
    let (b_h, rest) = rest.split_at(HIDDEN);
    let (w_out, rest) = rest.split_at(W_OUT);
    let (b_out, w_skip) = rest.split_at(OUTPUTS + MEMORY);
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
    for (o, yo) in y.iter_mut().take(OUTPUTS).enumerate() {
        for k in 0..SKIP {
            *yo += w_skip[o * SKIP + k] * input[SKIP_FROM + k];
        }
    }
    for (yo, w) in y.iter_mut().zip(whim) {
        *yo += w;
    }
    // Nothing asked, nothing to answer.
    if input[SKIP_FROM..SKIP_FROM + ASK_KINDS]
        .iter()
        .all(|&a| a == 0.0)
    {
        y[ANSWER] = f32::NEG_INFINITY;
    }
    let go = GOES[best(&y[..GO_COUNT])];
    let task = TASK_LIST[best(&y[GO_COUNT..GO_COUNT + TASKS])];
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

/// How strong whims are against the brain's scores. Each output's whim is drawn so that a
/// choice the brain scores `k` lower than its best is still taken about `e^-k` times as often
/// (the Gumbel draw): a person mostly does what they lean to, now and then something they
/// lean less to, and almost never what they lean hard against. The same in training and in
/// life, so a brain learns with the whims it will live with.
pub const WHIM: f32 = 1.0;

/// A whim for each output from `unit`, a source of numbers in 0..1.
pub fn whim(unit: impl FnMut() -> f32) -> [f32; OUTPUTS] {
    whim_of(WHIM, unit)
}

/// Whims at `strength` (see [`WHIM`]).
pub fn whim_of(strength: f32, mut unit: impl FnMut() -> f32) -> [f32; OUTPUTS] {
    std::array::from_fn(|_| strength * gumbel(unit()))
}

/// A Gumbel draw from `u` in 0..1: `-ln(-ln u)`.
pub fn gumbel(u: f32) -> f32 {
    let u = u.clamp(1e-7, 1.0 - 1e-7);
    -ln(-ln(u))
}

/// Natural log with only `+ - * /` and the float's own exponent bits, the same on every
/// machine: x = m 2^e with m in 1..2, ln m by its series in (m-1)/(m+1). Good to about 1e-6.
pub fn ln(x: f32) -> f32 {
    debug_assert!(x > 0.0);
    let bits = x.to_bits();
    let e = ((bits >> 23) & 0xff) as i32 - 127;
    let m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let series =
        t * (2.0 + t2 * (2.0 / 3.0 + t2 * (2.0 / 5.0 + t2 * (2.0 / 7.0 + t2 * (2.0 / 9.0)))));
    e as f32 * std::f32::consts::LN_2 + series
}

/// The name of each input, in the order the senses give them. A saved brain carries these, so
/// a brain saved before an input was added still loads (see [`from_file`]).
pub const INPUT_NAMES: [&str; INPUTS] = [
    "hunger",
    "thirst",
    "cold",
    "hot",
    "sleepy",
    "wet",
    "full",
    "weak",
    "core_low",
    "food_carried",
    "wood_carried",
    "here_berries",
    "here_fish",
    "here_wood",
    "here_water",
    "here_fire",
    "here_roof",
    "here_store",
    "here_field",
    "here_others",
    "water_far",
    "water_there",
    "berries_far",
    "berries_there",
    "shore_far",
    "shore_there",
    "wood_far",
    "wood_there",
    "fire_far",
    "fire_there",
    "roof_far",
    "roof_there",
    "store_far",
    "store_there",
    "field_far",
    "field_there",
    "person_far",
    "people",
    "light",
    "day_length",
    "summer",
    "spring",
    "air",
    "wind",
    "rain",
    "snow",
    "nearest_person_m",
    "hunger_near",
    "boldness",
    "curiosity",
    "sociability",
    "diligence",
    "empathy",
    "temper",
    "patience",
    "ask_wood",
    "ask_food",
    "ask_build",
    "ask_sow",
    "ask_in_hand",
    "ask_far",
];

/// The name of each output, then of each number of memory carried on.
pub const OUTPUT_NAMES: [&str; OUTPUTS + MEMORY] = [
    "go_here",
    "go_water",
    "go_berries",
    "go_shore",
    "go_wood",
    "go_fire",
    "go_shelter",
    "go_store",
    "go_field",
    "go_person",
    "go_asked",
    "sleep",
    "rest",
    "eat",
    "drink",
    "pick",
    "fish",
    "gather",
    "fire",
    "build",
    "drop",
    "take",
    "farm",
    "answer",
    "hurry",
    "memory0",
    "memory1",
    "memory2",
    "memory3",
    "memory4",
    "memory5",
    "memory6",
    "memory7",
];

const FILE_HEAD: &str = "settler brain 1";

/// Names of the skip inputs, as in [`INPUT_NAMES`].
fn skip_names() -> Vec<&'static str> {
    INPUT_NAMES[SKIP_FROM..SKIP_FROM + SKIP].to_vec()
}

fn memory_name(k: usize) -> String {
    format!("memory{k}")
}

/// A brain as a file: a short text head naming every input and output, then the weights as
/// little-endian f32s.
pub fn to_file(w: &[f32]) -> Vec<u8> {
    let mut ins: Vec<String> = INPUT_NAMES.iter().map(|s| s.to_string()).collect();
    ins.extend((0..MEMORY).map(memory_name));
    let head = format!(
        "{FILE_HEAD}\nhidden {HIDDEN}\ninputs {}\noutputs {}\nskip {}\nweights\n",
        ins.join(","),
        OUTPUT_NAMES.join(","),
        skip_names().join(",")
    );
    let mut out = head.into_bytes();
    out.extend(to_bytes(w));
    out
}

/// A brain from a file written by [`to_file`], by any version of this module: each weight goes
/// to the input and output of the same name. Inputs, outputs and hidden units the file does
/// not have start at nought, so they change nothing until training finds a use for them;
/// inputs and outputs that are no longer read are dropped. Bare weights of today's shape (an
/// older save) load as they are.
pub fn from_file(b: &[u8]) -> Option<Vec<f32>> {
    if !b.starts_with(FILE_HEAD.as_bytes()) {
        return from_bytes(b);
    }
    let mark = b"\nweights\n";
    let at = b.windows(mark.len()).position(|w| w == mark)?;
    let head = std::str::from_utf8(&b[..at]).ok()?;
    let body = &b[at + mark.len()..];
    let mut hidden = 0usize;
    let mut ins: Vec<&str> = Vec::new();
    let mut outs: Vec<&str> = Vec::new();
    let mut skips: Vec<&str> = Vec::new();
    for line in head.lines() {
        if let Some(v) = line.strip_prefix("hidden ") {
            hidden = v.trim().parse().ok()?;
        } else if let Some(v) = line.strip_prefix("inputs ") {
            ins = v.split(',').collect();
        } else if let Some(v) = line.strip_prefix("outputs ") {
            outs = v.split(',').collect();
        } else if let Some(v) = line.strip_prefix("skip ") {
            skips = v.split(',').collect();
        }
    }
    let (fi, fo) = (ins.len(), outs.len());
    // Outputs in the file before its memory: the straight weights reach only those.
    let fo_only = outs.iter().filter(|o| !o.starts_with("memory")).count();
    let n = fi * hidden + hidden + hidden * fo + fo;
    let n_skip = skips.len() * fo_only;
    if body.len() != (n + n_skip) * 4 || hidden == 0 {
        return None;
    }
    let (chunks, _) = body.as_chunks::<4>();
    let old: Vec<f32> = chunks.iter().map(|c| f32::from_le_bytes(*c)).collect();
    let (o_in, rest) = old.split_at(fi * hidden);
    let (o_bh, rest) = rest.split_at(hidden);
    let (o_out, rest) = rest.split_at(hidden * fo);
    let (o_bo, o_skip) = rest.split_at(fo);
    let mut now_ins: Vec<String> = INPUT_NAMES.iter().map(|s| s.to_string()).collect();
    now_ins.extend((0..MEMORY).map(memory_name));
    let in_of: Vec<Option<usize>> = now_ins
        .iter()
        .map(|nm| ins.iter().position(|o| o == nm))
        .collect();
    let out_of: Vec<Option<usize>> = OUTPUT_NAMES
        .iter()
        .map(|nm| outs.iter().position(|o| o == nm))
        .collect();
    let mut w = vec![0.0f32; WEIGHTS];
    let (w_in, rest) = w.split_at_mut(W_IN);
    let (b_h, rest) = rest.split_at_mut(HIDDEN);
    let (w_out, rest) = rest.split_at_mut(W_OUT);
    let (b_out, w_skip) = rest.split_at_mut(OUTPUTS + MEMORY);
    for j in 0..HIDDEN.min(hidden) {
        for (k, from) in in_of.iter().enumerate() {
            if let Some(f) = from {
                w_in[j * IN + k] = o_in[j * fi + f];
            }
        }
        b_h[j] = o_bh[j];
    }
    for (o, from) in out_of.iter().enumerate() {
        if let Some(f) = from {
            for j in 0..HIDDEN.min(hidden) {
                w_out[o * HIDDEN + j] = o_out[f * hidden + j];
            }
            b_out[o] = o_bo[*f];
        }
    }
    let skip_of: Vec<Option<usize>> = skip_names()
        .iter()
        .map(|nm| skips.iter().position(|o| o == nm))
        .collect();
    for (o, from) in out_of.iter().take(OUTPUTS).enumerate() {
        let Some(f) = from else { continue };
        if *f >= fo_only {
            continue;
        }
        for (k, sf) in skip_of.iter().enumerate() {
            if let Some(sf) = sf {
                w_skip[o * SKIP + k] = o_skip[f * skips.len() + sf];
            }
        }
    }
    Some(w)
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
    fn a_brain_file_round_trips_and_survives_a_new_input() {
        let w = weights(5);
        assert_eq!(from_file(&to_file(&w)).unwrap(), w);
        // An older brain without the input "snow": every other weight carries over, and the
        // missing input reads nothing.
        let file = String::from_utf8_lossy(&to_file(&w)).to_string();
        let head_end = file.find("\nweights\n").unwrap();
        let mut ins: Vec<String> = INPUT_NAMES.iter().map(|s| s.to_string()).collect();
        ins.extend((0..MEMORY).map(memory_name));
        let gone = ins.iter().position(|s| s == "snow").unwrap();
        let old_ins: Vec<String> = ins.iter().filter(|s| *s != "snow").cloned().collect();
        let mut old = Vec::new();
        for j in 0..HIDDEN {
            for k in 0..IN {
                if k != gone {
                    old.push(w[j * IN + k]);
                }
            }
        }
        old.extend_from_slice(&w[W_IN..]);
        let head = file[..head_end]
            .lines()
            .map(|l| {
                if l.starts_with("inputs ") {
                    format!("inputs {}", old_ins.join(","))
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut bytes = format!("{head}\nweights\n").into_bytes();
        bytes.extend(to_bytes(&old));
        let back = from_file(&bytes).unwrap();
        for j in 0..HIDDEN {
            for k in 0..IN {
                let want = if k == gone { 0.0 } else { w[j * IN + k] };
                assert_eq!(back[j * IN + k], want);
            }
        }
        assert_eq!(&back[W_IN..], &w[W_IN..]);
    }

    #[test]
    fn a_brain_saved_before_the_straight_ask_weights_loads_with_them_at_nought() {
        let w = weights(7);
        let file = String::from_utf8_lossy(&to_file(&w)).to_string();
        let head_end = file.find("\nweights\n").unwrap();
        let head: String = file[..head_end]
            .lines()
            .filter(|l| !l.starts_with("skip "))
            .collect::<Vec<_>>()
            .join("\n");
        let mut bytes = format!("{head}\nweights\n").into_bytes();
        bytes.extend(to_bytes(&w[..WEIGHTS - W_SKIP]));
        let back = from_file(&bytes).unwrap();
        assert_eq!(&back[..WEIGHTS - W_SKIP], &w[..WEIGHTS - W_SKIP]);
        assert!(back[WEIGHTS - W_SKIP..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn the_ask_part_changes_nothing_when_nothing_is_asked() {
        let w = weights(11);
        let mut moved = w.clone();
        for (x, on) in moved.iter_mut().zip(ask_part()) {
            if on {
                *x += 3.0;
            }
        }
        let mut input = [0.0f32; INPUTS];
        for (k, v) in input.iter_mut().enumerate() {
            *v = (k as f32 * 0.61) % 1.0 - 0.5;
        }
        for v in &mut input[SKIP_FROM..SKIP_FROM + SKIP] {
            *v = 0.0;
        }
        input[INPUTS - 1] = 1.0;
        let (a, ma) = think(&w, &input, &[0.1; MEMORY], &[0.0; OUTPUTS]);
        let (b, mb) = think(&moved, &input, &[0.1; MEMORY], &[0.0; OUTPUTS]);
        assert_eq!((a, ma), (b, mb));
        // Asked, the straight weights reach the choice.
        input[SKIP_FROM] = 1.0;
        let mut only = vec![0.0; WEIGHTS];
        only[WEIGHTS - W_SKIP + (GO_COUNT + 6) * SKIP] = 50.0;
        let (c, _) = think(&only, &input, &[0.0; MEMORY], &[0.0; OUTPUTS]);
        assert_eq!(c.task, Task::Gather);
    }

    #[test]
    fn ln_and_gumbel_whims() {
        for x in [1e-6f32, 0.01, 0.5, 1.0, 2.0, 7.3, 1e5] {
            assert!((ln(x) - x.ln()).abs() < 2e-6 * x.ln().abs().max(1.0), "{x}");
        }
        // A choice scored 1 lower wins about e^-1 as often against one rival.
        let mut r = 12345u32;
        let mut unit = || {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            r as f32 / u32::MAX as f32
        };
        let n = 20_000;
        let low = (0..n)
            .filter(|_| gumbel(unit()) - 1.0 > gumbel(unit()))
            .count() as f32
            / n as f32;
        let want = (-1.0f32).exp() / (1.0 + (-1.0f32).exp());
        assert!((low - want).abs() < 0.02, "{low} vs {want}");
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
