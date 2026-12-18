//! Mixing recordings from the world. The rules live in `data/sounds.json`, which Director Studio
//! reads too: each sound has layers, each layer plays recordings named after it, and curves turn
//! sim values into each layer's volume and pitch. Nothing here knows about any one surface.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::ground::Surface;

/// The rules file, as shipped.
pub const RULES_JSON: &str = include_str!("../data/sounds.json");

/// `[input, value]` points with straight lines between them, flat past the ends.
#[derive(Clone, Debug, Deserialize)]
pub struct Curve {
    pub input: String,
    pub points: Vec<[f64; 2]>,
}

impl Curve {
    pub fn at(&self, x: f64) -> f64 {
        let p = &self.points;
        let Some(first) = p.first() else { return 1.0 };
        if x <= first[0] {
            return first[1];
        }
        for w in p.windows(2) {
            let ([x0, y0], [x1, y1]) = (w[0], w[1]);
            if x <= x1 {
                let t = if x1 > x0 { (x - x0) / (x1 - x0) } else { 1.0 };
                return y0 + (y1 - y0) * t;
            }
        }
        p[p.len() - 1][1]
    }

    /// Reads its input; an input that isn't given leaves the curve out (1).
    fn of(&self, inputs: &Inputs) -> f64 {
        inputs.get(&self.input).map_or(1.0, |&x| self.at(x))
    }
}

fn product(curves: &[Curve], inputs: &Inputs) -> f64 {
    curves.iter().map(|c| c.of(inputs)).product()
}

#[derive(Clone, Debug, Deserialize)]
pub struct Air {
    pub means: String,
    pub falloff_db_per_doubling: f64,
    pub cutoff_hz: Curve,
    pub floor_db: Curve,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Input {
    pub key: String,
    pub from: String,
    pub min: f64,
    pub max: f64,
    pub means: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Layer {
    pub key: String,
    pub means: String,
    #[serde(default)]
    pub volume: Vec<Curve>,
    #[serde(default)]
    pub pitch: Vec<Curve>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Sound {
    pub key: String,
    pub means: String,
    /// How loud it is 1 m away at its plainest, dB.
    pub loud_db: f64,
    #[serde(default)]
    pub loud: Vec<Curve>,
    #[serde(default)]
    pub pitch: Vec<Curve>,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Rules {
    pub about: String,
    pub air: Air,
    pub inputs: Vec<Input>,
    pub sounds: Vec<Sound>,
}

/// The shipped rules, read once.
pub fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| serde_json::from_str(RULES_JSON).expect("data/sounds.json"))
}

impl Rules {
    pub fn sound(&self, key: &str) -> Option<&Sound> {
        self.sounds.iter().find(|s| s.key == key)
    }
}

/// Input values by key.
pub type Inputs = HashMap<String, f64>;

/// The ground under a foot, as inputs.
pub fn ground_inputs(s: &Surface) -> Inputs {
    [
        ("hard", s.hard),
        ("loose", s.loose),
        ("grain_mm", s.grain_mm),
        ("mud", s.mud),
        ("snow", s.snow),
        ("cold", s.cold),
        ("water", s.water),
        ("stems", s.stems),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

/// One layer as it should play right now.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerMix {
    pub key: String,
    /// Linear gain at the ear, air included.
    pub gain: f64,
    /// Playback rate: 1 plays the recording as is.
    pub pitch: f64,
}

/// A sound as the ear gets it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mix {
    /// Loudness at the ear, dB, before layers split it.
    pub ear_db: f64,
    /// Quiet enough to drop at this zoom.
    pub audible: bool,
    /// Low-pass for distance, Hz.
    pub cutoff_hz: f64,
    pub layers: Vec<LayerMix>,
}

fn db(g: f64) -> f64 {
    20.0 * g.max(1e-9).log10()
}

impl Sound {
    /// Mixes this sound for the given inputs. Volume and pitch of a layer are the products of
    /// its curves; the air then takes distance off and the zoom decides if it is still heard.
    pub fn mix(&self, air: &Air, inputs: &Inputs) -> Mix {
        let d = inputs.get("distance_m").copied().unwrap_or(1.0).max(1.0);
        let ear_db =
            self.loud_db + db(product(&self.loud, inputs)) - air.falloff_db_per_doubling * d.log2();
        let floor = air.floor_db.of(inputs);
        let at_ear = 10f64.powf((ear_db - self.loud_db) / 20.0);
        let pitch = product(&self.pitch, inputs);
        Mix {
            ear_db,
            audible: ear_db >= floor,
            cutoff_hz: air.cutoff_hz.at(d),
            layers: self
                .layers
                .iter()
                .map(|l| LayerMix {
                    key: l.key.clone(),
                    gain: product(&l.volume, inputs) * at_ear,
                    pitch: pitch * product(&l.pitch, inputs),
                })
                .collect(),
        }
    }
}
