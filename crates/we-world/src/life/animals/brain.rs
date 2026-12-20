//! Brains: a small learned net that turns what an animal senses into what it wants to do.
//!
//! Nothing in here knows what is good for an animal. The net reads a fixed list of numbers
//! ([`INPUTS`]: what it sees, hears and smells around it, the ground under it, its own body,
//! the light and heat of the hour, the snow and the time of year, and what it carried over from
//! its last step) and gives back
//! a fixed list ([`Out`]): which way to face, which gait and how hard, head down to feed,
//! drink, lie down, call. What those choices are worth is found only by living with them: the
//! weights come from training runs where animals that stay alive and in good condition pass
//! theirs on.
//!
//! Shape: inputs and the carried memory feed one layer of [`HIDDEN`] units; the hidden layer
//! feeds the outputs and the next step's memory ([`MEMORY`] numbers). About 3,000 weights.
//!
//! Every animal has its own copy of the weights ([`Mind`]). A kind's trained core is where
//! copies start; later, young may inherit a parent's copy with small changes.
//!
//! Determinism: only `+ - * /` (the squashing is x / (1 + |x|), not `tanh`), summed in a fixed
//! order, so a replay gives the same choices on every machine.

use super::body::{Gait, Intent};

/// Nearest others an animal keeps track of (starlings watch 6 or 7, Ballerini et al. 2008).
pub const NEIGHBOURS: usize = 6;
/// Numbers per neighbour: there, ahead, to the right, how far, same kind, eats meat, size,
/// its speed, its heading ahead, its heading to the right, seen (not only heard or smelled).
pub const PER_NEIGHBOUR: usize = 11;
/// Numbers about the ground: food here, ahead, left, right, behind; water seen, ahead, to the
/// right, how far, at water; slope ahead; cover around.
pub const GROUND: usize = 12;
/// Numbers about its own body: hunger, thirst, rest owed, heat, condition, speed, breath left,
/// young, grown.
pub const BODY: usize = 9;
/// Light and felt heat.
pub const DAY: usize = 2;
/// Its kind, as numbers of its body: weight, share of meat in its food, top speed.
pub const KIND: usize = 3;
/// The season as felt: snow under its feet, snow ahead against here, and the time of year as a
/// point going round a circle (two numbers, so December sits next to January).
pub const SEASON: usize = 4;
/// Everything the senses give, before memory.
pub const INPUTS: usize = NEIGHBOURS * PER_NEIGHBOUR + GROUND + BODY + DAY + KIND + SEASON;
/// The senses brains had before [`SEASON`] was added: their weights are widened on reading
/// ([`read`]), with nothing yet drawn from the new senses.
const INPUTS_BEFORE_SEASON: usize = INPUTS - SEASON;
/// Numbers a brain carries from one step to the next.
pub const MEMORY: usize = 8;
/// Units in the hidden layer.
pub const HIDDEN: usize = 24;
/// Outputs: face ahead, face right, four gait scores, pace, feed, drink, lie, call.
pub const OUTPUTS: usize = 11;

const IN: usize = INPUTS + MEMORY;
const W_IN: usize = IN * HIDDEN;
const W_OUT: usize = HIDDEN * (OUTPUTS + MEMORY);
/// Weights in one brain.
pub const WEIGHTS: usize = W_IN + HIDDEN + W_OUT + OUTPUTS + MEMORY;

/// Squash a number into -1..1 with only `+ - * /`.
#[inline]
pub fn squash(x: f32) -> f32 {
    x / (1.0 + x.abs())
}

/// The time of year as a point going round a circle, from the month (0 = January) and the
/// share of it gone: (cos, sin) of the year's angle from mid-January, with only `+ - * /`
/// (a cubic close to the sine, exact at the quarters).
pub fn year_point(month: usize, share: f32) -> (f32, f32) {
    let turn = (month as f32 + share - 0.5) / 12.0;
    let cos = |t: f32| {
        let t = t - (t as i32 as f32) + if t < 0.0 { 1.0 } else { 0.0 };
        let u = if t < 0.5 { t } else { 1.0 - t };
        let y = 4.0 * u - 1.0;
        -(y * (1.5 - 0.5 * y * y))
    };
    (cos(turn), cos(turn - 0.25))
}

/// What a brain asks for this step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Out {
    /// Where to face, in the animal's own frame: ahead and to the right, -1..1 each.
    pub ahead: f32,
    pub right: f32,
    pub gait: Gait,
    /// How hard within the gait, 0..1.
    pub pace: f32,
    /// Head down feeding.
    pub feed: bool,
    pub drink: bool,
    pub lie: bool,
    pub call: bool,
}

impl Out {
    /// The [`Intent`] for the body, turned back from the animal's frame to the map, given the
    /// way it faces now (a unit vector, x east, y south). Right of (dx, dy) is (-dy, dx).
    pub fn intent(&self, facing: (f32, f32)) -> Intent {
        let (fx, fy) = facing;
        let dir = (
            fx * self.ahead - fy * self.right,
            fy * self.ahead + fx * self.right,
        );
        Intent {
            dir,
            gait: if self.lie { Gait::Stand } else { self.gait },
            pace: self.pace,
        }
    }
}

/// One animal's brain: its own copy of the weights and what it carries between steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Mind {
    pub weights: Vec<f32>,
    pub memory: [f32; MEMORY],
}

impl Mind {
    /// A fresh mind with a copy of `core`'s weights.
    pub fn from_core(core: &[f32]) -> Mind {
        assert_eq!(core.len(), WEIGHTS, "a brain has {WEIGHTS} weights");
        Mind {
            weights: core.to_vec(),
            memory: [0.0; MEMORY],
        }
    }

    /// One step: `input` is the [`INPUTS`] numbers from the senses.
    pub fn step(&mut self, input: &[f32; INPUTS]) -> Out {
        let (out, memory) = think(&self.weights, input, &self.memory);
        self.memory = memory;
        out
    }
}

/// The forward pass on bare weights.
pub fn think(w: &[f32], input: &[f32; INPUTS], memory: &[f32; MEMORY]) -> (Out, [f32; MEMORY]) {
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
    // Gait: the highest score, ties to the slower one.
    let mut g = 0;
    for k in 1..4 {
        if y[2 + k] > y[2 + g] {
            g = k;
        }
    }
    let out = Out {
        ahead: squash(y[0]),
        right: squash(y[1]),
        gait: super::body::GAITS[g],
        pace: 0.5 + 0.5 * squash(y[6]),
        feed: y[7] > 0.0,
        drink: y[8] > 0.0,
        lie: y[9] > 0.0,
        call: y[10] > 0.0,
    };
    let mut mem = [0.0f32; MEMORY];
    for (k, m) in mem.iter_mut().enumerate() {
        *m = squash(y[OUTPUTS + k]);
    }
    (out, mem)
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

/// Weights in a brain from before [`SEASON`].
const WEIGHTS_BEFORE_SEASON: usize = WEIGHTS - SEASON * HIDDEN;

/// Weights from bytes of this brain or of one from before the season senses: an older brain
/// gets zero weights from the new senses, so it chooses exactly as it did.
pub fn read(b: &[u8]) -> Option<Vec<f32>> {
    if let Some(w) = from_bytes(b) {
        return Some(w);
    }
    if b.len() != WEIGHTS_BEFORE_SEASON * 4 {
        return None;
    }
    let (chunks, _) = b.as_chunks::<4>();
    let old: Vec<f32> = chunks.iter().map(|c| f32::from_le_bytes(*c)).collect();
    let old_in = INPUTS_BEFORE_SEASON + MEMORY;
    let mut w = Vec::with_capacity(WEIGHTS);
    for j in 0..HIDDEN {
        let row = &old[j * old_in..(j + 1) * old_in];
        w.extend_from_slice(&row[..INPUTS_BEFORE_SEASON]);
        w.extend(std::iter::repeat_n(0.0, SEASON));
        w.extend_from_slice(&row[INPUTS_BEFORE_SEASON..]);
    }
    w.extend_from_slice(&old[HIDDEN * old_in..]);
    debug_assert_eq!(w.len(), WEIGHTS);
    Some(w)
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
    fn the_year_goes_round() {
        let (c, s) = year_point(0, 0.5);
        assert!((c - 1.0).abs() < 1e-5 && s.abs() < 1e-5, "{c} {s}");
        let (c, s) = year_point(3, 0.5);
        assert!(c.abs() < 1e-5 && (s - 1.0).abs() < 1e-5, "{c} {s}");
        let (c, _) = year_point(6, 0.5);
        assert!((c + 1.0).abs() < 1e-5);
        // December sits next to January.
        let (a, b) = (year_point(11, 0.9), year_point(0, 0.1));
        assert!((a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.1);
    }

    #[test]
    fn weights_round_trip_through_bytes() {
        let w = weights(9);
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
        assert!(from_bytes(&[0; 8]).is_none());
    }

    const _SMALL: () = assert!(WEIGHTS < 4_000, "a brain stays small");

    #[test]
    fn a_brain_from_before_the_seasons_chooses_as_it_did() {
        // An old brain: rows of INPUTS_BEFORE_SEASON + MEMORY, then the rest.
        let old_in = INPUTS_BEFORE_SEASON + MEMORY;
        let old = {
            let mut w = weights(5);
            w.truncate(WEIGHTS_BEFORE_SEASON);
            w
        };
        let new = read(&to_bytes(&old)).unwrap();
        assert_eq!(new.len(), WEIGHTS);
        // Same choice whatever the season senses say, and the same as the old net's own pass.
        let mut input = [0.0f32; INPUTS];
        for (k, v) in input.iter_mut().enumerate() {
            *v = (k as f32 * 0.21) % 1.0 - 0.4;
        }
        let (a, _) = think(&new, &input, &[0.1; MEMORY]);
        for v in &mut input[INPUTS_BEFORE_SEASON..] {
            *v = 0.9;
        }
        let (b, _) = think(&new, &input, &[0.1; MEMORY]);
        assert_eq!(a, b);
        // The hidden layer reads the old weights in their old places.
        assert_eq!(new[..INPUTS_BEFORE_SEASON], old[..INPUTS_BEFORE_SEASON]);
        assert_eq!(new[INPUTS + MEMORY], old[old_in]);
        assert!(read(&[0; 12]).is_none());
    }

    #[test]
    fn facing_turns_back_to_the_map() {
        let o = Out {
            ahead: 0.0,
            right: 1.0,
            gait: Gait::Walk,
            pace: 0.5,
            feed: false,
            drink: false,
            lie: false,
            call: false,
        };
        // Facing east, its right is south.
        assert_eq!(o.intent((1.0, 0.0)).dir, (0.0, 1.0));
        // Facing north, its right is east.
        assert_eq!(o.intent((0.0, -1.0)).dir, (1.0, 0.0));
    }
}
