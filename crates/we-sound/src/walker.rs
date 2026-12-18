//! What is stepping. The world has no animals yet, so these are test bodies with real-world
//! numbers; once animals live in the sim their bodies will come from there.

/// How a gait falls: one stride, and when in it each foot lands (share of the stride).
#[derive(Clone, Copy, Debug)]
pub struct Gait {
    pub name: &'static str,
    /// Seconds per stride.
    pub stride: f64,
    pub beats: &'static [f64],
    /// How hard each foot comes down, relative (a gallop lands about three times a walk).
    pub impact: f64,
    /// Heel then toe: a second, softer contact just after each landing.
    pub heel_toe: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Walker {
    pub name: &'static str,
    pub kg: f64,
    /// Hardness of what touches the ground: bare skin is soft, hoof horn is hard.
    pub striker: f64,
    /// Footprint relative to a hoof.
    pub area: f64,
    pub gaits: &'static [Gait],
}

impl Walker {
    pub fn gait(&self, name: &str) -> Option<&Gait> {
        self.gaits.iter().find(|g| g.name == name)
    }
}

/// Horse gaits (Laffi et al. 2024, "The rhythm of horse gaits"): the walk is four even beats,
/// the trot two diagonal pairs, the canter three beats then a float, the gallop four quick
/// beats then a float.
pub const HORSE: Walker = Walker {
    name: "horse",
    kg: 500.0,
    striker: 0.8,
    area: 1.0,
    gaits: &[
        Gait {
            name: "walk",
            stride: 1.15,
            beats: &[0.0, 0.25, 0.5, 0.75],
            impact: 0.6,
            heel_toe: false,
        },
        Gait {
            name: "trot",
            stride: 0.72,
            beats: &[0.0, 0.035, 0.5, 0.535],
            impact: 1.0,
            heel_toe: false,
        },
        Gait {
            name: "canter",
            stride: 0.62,
            beats: &[0.0, 0.2, 0.235, 0.42],
            impact: 1.3,
            heel_toe: false,
        },
        Gait {
            name: "gallop",
            stride: 0.44,
            beats: &[0.0, 0.11, 0.3, 0.39],
            impact: 1.7,
            heel_toe: false,
        },
    ],
};

pub const PERSON: Walker = Walker {
    name: "person",
    kg: 70.0,
    striker: 0.25,
    area: 0.6,
    gaits: &[
        Gait {
            name: "walk",
            stride: 1.05,
            beats: &[0.0, 0.5],
            impact: 0.55,
            heel_toe: true,
        },
        Gait {
            name: "run",
            stride: 0.68,
            beats: &[0.0, 0.5],
            impact: 1.2,
            heel_toe: false,
        },
    ],
};

pub const GOAT: Walker = Walker {
    name: "goat",
    kg: 40.0,
    striker: 0.75,
    area: 0.35,
    gaits: &[
        Gait {
            name: "walk",
            stride: 0.8,
            beats: &[0.0, 0.25, 0.5, 0.75],
            impact: 0.5,
            heel_toe: false,
        },
        Gait {
            name: "trot",
            stride: 0.5,
            beats: &[0.0, 0.03, 0.5, 0.53],
            impact: 0.9,
            heel_toe: false,
        },
    ],
};

pub const ALL: [Walker; 3] = [HORSE, PERSON, GOAT];
