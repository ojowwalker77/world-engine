//! The sound rules the engine has, one per kind of sound. Each is judged by ear as a whole:
//! a rule is approved for every ground it plays on, not clip by clip.

/// A sound rule: its key and what it does, in plain words.
pub struct Rule {
    pub key: &'static str,
    pub means: &'static str,
}

pub const RULES: &[Rule] = &[
    Rule {
        key: "footstep",
        means: "A foot or hoof landing on the ground of a cell: thud, ring, grains, snow, mud, \
            splash and brushing stems, each scaled by the ground and the walker.",
    },
    Rule {
        key: "stream",
        means: "Running water as a cloud of bubbles: how many and how big from the month's \
                flow and the slope of the bed, with a roar when the flow is big.",
    },
    Rule {
        key: "rain",
        means: "Rain landing near the ear: drops on water, leaves, grass, snow or bare ground in \
                the shares the cell has, more and bigger drops the harder it rains.",
    },
    Rule {
        key: "thunder",
        means: "Thunder from a lightning strike: every bit of the channel heard when its sound \
                arrives, so distance sets the delay, the crack, the rumble and how dull it is.",
    },
];
