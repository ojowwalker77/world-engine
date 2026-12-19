//! Brains: a small learned net that turns what an animal senses into what it wants to do.
//!
//! Nothing in here knows what is good for an animal. The net reads a fixed list of numbers
//! ([`INPUTS`]: what it sees, hears and smells around it, the ground under it, its own body,
//! the light and heat of the hour, and what it carried over from its last step) and gives back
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
/// Everything the senses give, before memory.
pub const INPUTS: usize = NEIGHBOURS * PER_NEIGHBOUR + GROUND + BODY + DAY + KIND;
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
    Some(
        b.chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    )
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

    const _SMALL: () = assert!(WEIGHTS < 4_000, "a brain stays small");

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
