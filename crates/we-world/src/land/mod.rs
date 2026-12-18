//! The land: rock, relief and sea, generated once from the world seed.
//!
//! Built bottom-up, the way the Earth made it, so each layer only reads the ones below it:
//! a rock column with faults and a volcano, lifted along a coast, upland, fault and rift, then
//! carved by rivers into ridges, valleys, cliffs and basins. Nothing is drawn by hand: a canyon
//! is where a river cut through the limestone into the sandstone below, a cliff is where hard
//! rock held, a flat floor is where sediment settled.
//!
//! Every field is stored as integers and is part of the world hash.

pub mod grid;
pub mod rock;
pub mod shape;

use we_core::prelude::*;

pub use rock::Rock;

/// What to build. Part of the world, so part of the hash.
#[derive(Clone, Debug, PartialEq)]
pub struct LandConfig {
    /// Cells per side.
    pub size: u32,
    /// Metres per cell side.
    pub cell_m: u32,
    /// Degrees north of the equator.
    pub latitude: i32,
    /// Roughly the height of the highest ground, in metres.
    pub relief_m: u32,
    /// Rounds of lifting and carving.
    pub erosion_steps: u32,
    /// How easily running water cuts rock.
    pub erodibility: f64,
}

impl Default for LandConfig {
    fn default() -> Self {
        Self {
            size: 256,
            cell_m: 120,
            latitude: 32,
            relief_m: 1500,
            erosion_steps: 160,
            erodibility: 3.0,
        }
    }
}

impl LandConfig {
    fn hash_into(&self, h: &mut StateHasher) {
        for v in [self.size, self.cell_m, self.relief_m, self.erosion_steps] {
            h.u32(v);
        }
        h.i32(self.latitude);
        h.u64(self.erodibility.to_bits());
    }
}

/// Bit flags on a cell.
pub mod flag {
    /// Open sea.
    pub const SEA: u8 = 1 << 0;
    /// On a fault line: springs, quakes and broken rock gather here.
    pub const FAULT: u8 = 1 << 1;
    /// Over the volcano.
    pub const VOLCANIC: u8 = 1 << 2;
}

/// The generated land. Read-only for now; slow change (erosion in play, floods moving rivers)
/// comes later.
#[derive(Resource, Clone, Debug)]
pub struct Land {
    pub config: LandConfig,
    size: usize,
    /// Height above sea level, centimetres.
    pub elevation: Vec<i32>,
    /// Rock at the surface.
    pub rock: Vec<Rock>,
    /// Loose sediment on top of the rock, centimetres.
    pub sediment: Vec<u32>,
    /// [`flag`] bits.
    pub flags: Vec<u8>,
}

impl Land {
    pub fn generate(config: LandConfig, rng: &mut Rng) -> Self {
        assert!(config.size >= 32, "land too small");
        let s = shape::shape(&config, rng);
        let n = config.size as usize;
        let cm = |m: f64| (m * 100.0).round() as i32;
        let mut flags = vec![0u8; n * n];
        for (i, f) in flags.iter_mut().enumerate() {
            if s.sea[i] {
                *f |= flag::SEA;
            }
            if s.fault[i] {
                *f |= flag::FAULT;
            }
            if s.volcanic[i] {
                *f |= flag::VOLCANIC;
            }
        }
        Self {
            config,
            size: n,
            elevation: s.h.iter().map(|&h| cm(h)).collect(),
            rock: s.rock,
            sediment: s.sediment.iter().map(|&d| cm(d).max(0) as u32).collect(),
            flags,
        }
    }

    /// Cells per side.
    pub fn size(&self) -> usize {
        self.size
    }

    pub fn index(&self, x: usize, y: usize) -> usize {
        y * self.size + x
    }

    pub fn has(&self, i: usize, f: u8) -> bool {
        self.flags[i] & f != 0
    }

    pub fn is_sea(&self, i: usize) -> bool {
        self.has(i, flag::SEA)
    }

    /// Height in metres.
    pub fn height_m(&self, i: usize) -> f64 {
        self.elevation[i] as f64 / 100.0
    }

    /// Steepest drop to a neighbour, as rise over run (0.5 is a 1 in 2 slope).
    pub fn slope(&self, i: usize) -> f64 {
        let g = grid::Grid { n: self.size };
        let cell = self.config.cell_m as f64 * 100.0;
        g.around(i)
            .map(|(j, d)| (self.elevation[i] - self.elevation[j]) as f64 / (d * cell))
            .fold(0.0, f64::max)
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        self.config.hash_into(h);
        for i in 0..self.elevation.len() {
            h.i32(self.elevation[i]);
            h.u32(self.sediment[i]);
            h.write(&[self.rock[i] as u8, self.flags[i]]);
        }
    }
}

/// Generates the [`Land`] when the world is built.
#[derive(Clone, Debug, Default)]
pub struct LandPlugin {
    pub config: LandConfig,
}

impl LandPlugin {
    pub const NAME: &'static str = "we.land";
}

impl Plugin for LandPlugin {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn build(&self, app: &mut SimApp) {
        let mut rng = app.stream(Self::NAME);
        let land = Land::generate(self.config.clone(), &mut rng);
        app.insert_resource(land);
    }

    fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
        world.resource::<Land>().hash_into(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small(seed: u64) -> Land {
        let config = LandConfig {
            size: 96,
            erosion_steps: 80,
            ..Default::default()
        };
        Land::generate(config, &mut Rng::from_seed(seed))
    }

    fn hash(l: &Land) -> u64 {
        let mut h = StateHasher::new();
        l.hash_into(&mut h);
        h.finish()
    }

    #[test]
    fn same_seed_same_land_other_seed_other_land() {
        assert_eq!(hash(&small(1)), hash(&small(1)));
        assert_ne!(hash(&small(1)), hash(&small(2)));
    }

    #[test]
    fn a_rift_coast_comes_out() {
        let l = small(3);
        let n = l.size();
        let sea = (0..n * n).filter(|&i| l.is_sea(i)).count();
        assert!(sea > n * n / 20 && sea < n * n / 3, "sea {sea}");
        // Sea on the west, land on the east.
        assert!(l.is_sea(l.index(0, n / 2)));
        assert!(!l.is_sea(l.index(n - 1, n / 2)));
        let top = l.elevation.iter().max().unwrap() / 100;
        assert!(top > 500, "highest ground {top} m");
        // Rivers cut through the caprock: more than the top layer shows.
        let kinds: std::collections::BTreeSet<_> = l.rock.iter().collect();
        assert!(kinds.len() >= 4, "{kinds:?}");
        assert!((0..n * n).any(|i| l.has(i, flag::FAULT)));
        assert!((0..n * n).any(|i| l.has(i, flag::VOLCANIC)));
    }

    #[test]
    fn every_land_cell_drains_somewhere() {
        let l = small(4);
        let g = grid::Grid { n: l.size() };
        let h: Vec<f64> = (0..g.len()).map(|i| l.height_m(i)).collect();
        let outlets: Vec<usize> = (0..g.len()).filter(|&i| l.is_sea(i)).collect();
        let d = grid::drain(g, &h, &outlets);
        assert_eq!(d.order.len(), g.len());
    }
}
