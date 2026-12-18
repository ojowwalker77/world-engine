//! The sound rules the engine has, one per kind of sound. Each is judged by ear as a whole:
//! a rule is approved for every ground it plays on, not clip by clip.

/// A sound rule: its key and what it does, in plain words.
pub struct Rule {
    pub key: &'static str,
    pub means: &'static str,
}

pub const RULES: &[Rule] = &[Rule {
    key: "footstep",
    means: "A foot or hoof landing on the ground of a cell: thud, ring, grains, snow, mud, \
            splash and brushing stems, each scaled by the ground and the walker.",
}];
