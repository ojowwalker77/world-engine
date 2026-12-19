//! The land: rock, relief and sea, generated once from the world seed.
//!
//! Built bottom-up, the way the Earth made it, so each layer only reads the ones below it:
//! a rock column with faults and a volcano, lifted along a coast, upland, fault and rift, then
//! carved by rivers into ridges, valleys, cliffs and basins. Nothing is drawn by hand: a canyon
//! is where a river cut through the limestone into the sandstone below, a cliff is where hard
//! rock held, a flat floor is where sediment settled.
//!
//! Every field is stored as integers and is part of the world hash.

pub mod climate;
pub mod grid;
pub mod rock;
pub mod shape;
pub mod soil;
pub mod water;

use we_core::prelude::*;

pub use rock::Rock;

/// The large-scale shape the land is lifted into before rivers carve it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    /// A small valley between two ridges with a stream leaving to the south: a home range for a
    /// few people. The default.
    Valley,
    /// A region tens of kilometres across: sea, upland, fault escarpment, dry rift, volcano.
    RiftCoast,
    /// Half a kilometre of an East African rift valley's floor at the foot of its fault scarp:
    /// lava and ash beds, a seasonal river, and a lake or salt pan where the floor is lowest.
    RiftFloor,
    /// A small stretch of the same rift floor out on the lake shore, far from the scarp:
    /// gentle ground of lava and ash beds, a brook coming in from the north, and the lake
    /// filling the lowest corner. A sandbox small enough to see all of.
    RiftShore,
    /// The same small lake-shore shape in the north: old granite with a thin skin of slate,
    /// scoured gentle by ice, a cool wet coastal climate with snowy winters.
    NorthShore,
    /// One designed sandbox on a northern lake (64 x 64 cells of 4 m): granite knolls with a
    /// small crag, a brook running down a ravine and across a wet meadow into the lake, a sand
    /// beach, a rocky point, an island, a bog in the south-west hollow and the lake's outlet
    /// over a rock lip in the east. The layout is drawn on purpose; rivers, soil, water and
    /// life are left to the sim.
    Sandbox,
}

/// What to build. Part of the world, so part of the hash.
#[derive(Clone, Debug, PartialEq)]
pub struct LandConfig {
    pub template: Template,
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
    /// Rain a year the west wind brings to the map's edge, mm (before the land wrings it out).
    pub rain_mm: u32,
    /// Distance to the sea when the map has none, km. Far inland, summers are hotter and
    /// winters colder.
    pub coast_km: u32,
    /// Land upstream of the map that drains into it, hectares (0: none). A small patch is only
    /// a stretch of a longer valley: its brook comes in at the north edge carrying the water of
    /// everything above.
    pub upstream_ha: u32,
}

impl Default for LandConfig {
    /// A small patch of ground about 500 m across (128 x 128 cells of 4 m): a brook, a low rise
    /// either side, a few outcrops. Enough for a handful of people to know every rock of it.
    fn default() -> Self {
        Self::patch()
    }
}

/// Cells per side of the land the game is played on: 136 cells of 4 m, about 540 m across, an
/// eighth more ground than the 128-cell patch (136² ≈ 1.13 × 128²).
/// The one place the play map's size is set; views and cameras read it back from the land.
/// 157 (630 m), 256 (1 km) and 512 (2 km) run too, but read as too big to play on, and at 512
/// the land rules carve deep gullies and drown the floor.
pub const PLAY_CELLS: u32 = 136;

impl LandConfig {
    /// The same country at `cells` per side, its relief grown with it so slopes stay as steep:
    /// a larger stretch of the same land, not the same hills stretched flat.
    pub fn grown_to(self, cells: u32) -> Self {
        Self {
            size: cells,
            relief_m: (self.relief_m as u64 * cells as u64 / self.size.max(1) as u64) as u32,
            ..self
        }
    }

    /// See [`LandConfig::default`].
    pub fn patch() -> Self {
        Self {
            template: Template::Valley,
            size: 128,
            cell_m: 4,
            latitude: 32,
            relief_m: 14,
            erosion_steps: 120,
            erodibility: 1.0,
            rain_mm: 650,
            coast_km: 40,
            upstream_ha: 300,
        }
    }

    /// A valley about 2.5 km across (128 x 128 cells of 20 m), 160 m from stream to ridge.
    pub fn valley() -> Self {
        Self {
            cell_m: 20,
            relief_m: 160,
            upstream_ha: 0,
            ..Self::patch()
        }
    }
}

impl LandConfig {
    /// A region about 30 km across with sea, upland, fault, rift and volcano.
    pub fn rift_coast() -> Self {
        Self {
            template: Template::RiftCoast,
            size: 256,
            cell_m: 120,
            relief_m: 1500,
            erosion_steps: 160,
            rain_mm: 420,
            coast_km: 0,
            upstream_ha: 0,
            ..Self::default()
        }
    }
}

impl LandConfig {
    /// Half a kilometre of an East African rift floor (128 x 128 cells of 4 m) near the equator:
    /// a 40 m fault scarp, a seasonal river from the highlands, a hot climate with one long dry
    /// season. Where the first people lived.
    pub fn rift_floor() -> Self {
        Self {
            template: Template::RiftFloor,
            size: 128,
            cell_m: 4,
            latitude: 3,
            relief_m: 40,
            erosion_steps: 120,
            rain_mm: 550,
            coast_km: 900,
            upstream_ha: 6000,
            ..Self::patch()
        }
    }
}

impl LandConfig {
    /// A sandbox on the rift lake's shore (48 x 48 cells of 4 m, about 190 m across), out on
    /// the floor away from the fault: about 8 m from the water to the highest ground, the same
    /// climate as the rift floor, and a brook draining 400 ha of floor to the north.
    pub fn rift_shore() -> Self {
        Self {
            template: Template::RiftShore,
            size: 48,
            relief_m: 8,
            upstream_ha: 4000,
            ..Self::rift_floor()
        }
    }
}

impl LandConfig {
    /// A sandbox on a lake shore in southern Norway (48 x 48 cells of 4 m, about 190 m
    /// across) at 61°N, 40 km from the sea: about 12 m from the water to the highest knoll,
    /// 1,100 mm of rain a year, a brook draining 600 ha of hills to the north.
    pub fn north_shore() -> Self {
        Self {
            template: Template::NorthShore,
            size: 48,
            cell_m: 4,
            latitude: 61,
            relief_m: 12,
            erosion_steps: 120,
            erodibility: 1.0,
            rain_mm: 1100,
            coast_km: 40,
            upstream_ha: 600,
        }
    }
}

impl LandConfig {
    /// The designed sandbox (see [`Template::Sandbox`]): the north shore's climate on a
    /// 256 m map, its brook draining 600 ha of hills to the north.
    pub fn sandbox() -> Self {
        Self {
            template: Template::Sandbox,
            size: 64,
            relief_m: 16,
            // One light round: enough to wear the drawn shapes in, not to undo them.
            erosion_steps: 1,
            erodibility: 0.1,
            ..Self::north_shore()
        }
    }
}

impl LandConfig {
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u8(self.template as u8);
        for v in [
            self.size,
            self.cell_m,
            self.relief_m,
            self.erosion_steps,
            self.rain_mm,
            self.coast_km,
            self.upstream_ha,
        ] {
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
    /// Water leaves the map here: the sea, or where the stream flows off the edge.
    pub const OUTLET: u8 = 1 << 3;
    /// A brook from beyond the map comes in here.
    pub const INLET: u8 = 1 << 4;
    /// Fresh cracks a quake opened beside the fault. Groundwater coming down the valley from
    /// beyond the map rises through them until they seal again.
    pub const CRACKED: u8 = 1 << 5;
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
    /// Heat, rain and seasons, worked out from the relief.
    pub climate: climate::Climate,
    /// Streams, springs, ponds, marsh and the water table.
    pub water: water::Water,
    /// Depth, texture, humus, acidity, salt and fertility of the soil.
    pub soil: soil::Soil,
    /// [`rock::deposit`] flags: flint, clay, salt, copper, obsidian, tin.
    pub deposits: Vec<u8>,
    /// Counts the times the ground changed shape after it was made (a quake's step, a new
    /// ash bed). Whatever keeps its own copy of the land's facts redoes it when this moves.
    pub reshaped: u32,
    /// Days until the fresh cracks of the last quake seal (0: none open).
    pub cracks_open_days: u32,
    /// The rock beds under each cell, top down: the height of each bed's base above sea
    /// level, cm, and its rock. Below the last lies [`Land::basement`]. A scarp or gully wall
    /// shows them in the order they were laid.
    pub beds: Vec<Vec<(i32, Rock)>>,
    pub basement: Rock,
}

impl Land {
    pub fn generate(config: LandConfig, rng: &mut Rng) -> Self {
        assert!(config.size >= 16, "land too small");
        let s = shape::shape(&config, rng);
        let n = config.size as usize;
        let cm = |m: f64| (m * 100.0).round() as i32;
        let mut flags = vec![0u8; n * n];
        for &o in &s.outlets {
            flags[o] |= flag::OUTLET;
        }
        if let Some(i) = s.inlet {
            flags[i] |= flag::INLET;
        }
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
        let mut land = Self {
            config,
            size: n,
            elevation: s.h.iter().map(|&h| cm(h)).collect(),
            rock: s.rock,
            sediment: s.sediment.iter().map(|&d| cm(d).max(0) as u32).collect(),
            flags,
            climate: climate::Climate {
                temp: Vec::new(),
                swing: Vec::new(),
                rain: Vec::new(),
                winter_rain: Vec::new(),
                pet: Vec::new(),
                sea_dist: Vec::new(),
                daylight: [0; 12],
                tropics: 0,
                belt: [0; 12],
            },
            water: water::Water::default(),
            soil: soil::Soil::default(),
            deposits: Vec::new(),
            reshaped: 0,
            cracks_open_days: 0,
            beds: s
                .beds
                .iter()
                .map(|b| b.iter().map(|&(m, r)| (cm(m), r)).collect())
                .collect(),
            basement: s.basement,
        };
        land.climate = climate::climate(&land);
        land.water = water::water(&land);
        land.soil = soil::soil(&land);
        land.deposits = soil::deposits(&land, rng);
        land
    }

    /// The ground moved (a quake, a new ash bed): work out its water again on the new shape,
    /// and tell the land's readers. Climate and soil stay as they are: a step of centimetres
    /// to a metre does not change the weather, and the soil moves with the ground.
    pub fn reshaped(&mut self) {
        self.water = water::water(self);
        self.reshaped += 1;
    }

    /// The rock at height `h_cm` (above sea level) under cell `i`: what a cliff or a gully
    /// wall shows there. River sediment on top, then the beds, then the basement. Above the
    /// ground there is none.
    pub fn rock_at(&self, i: usize, h_cm: i32) -> Option<Rock> {
        if h_cm > self.elevation[i] {
            return None;
        }
        if self.volcanic(i) {
            return Some(Rock::Basalt);
        }
        if h_cm > self.elevation[i] - self.sediment[i] as i32 && self.rock[i] == Rock::Alluvium {
            return Some(Rock::Alluvium);
        }
        Some(
            self.beds[i]
                .iter()
                .find(|&&(base, _)| h_cm > base)
                .map_or(self.basement, |&(_, r)| r),
        )
    }

    fn volcanic(&self, i: usize) -> bool {
        self.has(i, flag::VOLCANIC)
    }

    /// The ground at cell `i` moved up (or down) by `cm`, beds and all.
    pub fn shift(&mut self, i: usize, cm: i32) {
        self.elevation[i] += cm;
        for b in self.beds[i].iter_mut() {
            b.0 += cm;
        }
    }

    /// A new bed `cm` thick of `rock` laid on top of cell `i`: the ground rises by it and it
    /// becomes the rock at the surface.
    pub fn lay_bed(&mut self, i: usize, cm: i32, rock: Rock) {
        let base = self.elevation[i];
        self.beds[i].insert(0, (base, rock));
        self.elevation[i] += cm;
        self.rock[i] = rock;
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

    /// Cells where water leaves the map.
    pub fn outlets(&self) -> Vec<usize> {
        (0..self.flags.len())
            .filter(|&i| self.has(i, flag::OUTLET))
            .collect()
    }

    /// Cells of drainage area each cell stands for: 1, plus the land upstream of the map at
    /// the inlet.
    pub fn catchment(&self) -> Vec<f64> {
        let cell_ha = (self.config.cell_m * self.config.cell_m) as f64 / 10_000.0;
        (0..self.flags.len())
            .map(|i| {
                if self.has(i, flag::INLET) {
                    1.0 + self.config.upstream_ha as f64 / cell_ha
                } else {
                    1.0
                }
            })
            .collect()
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
        self.climate.hash_into(h);
        self.water.hash_into(h);
        self.soil.hash_into(h);
        h.write(&self.deposits);
        h.u32(self.reshaped);
        h.u32(self.cracks_open_days);
        for b in &self.beds {
            for &(base, r) in b {
                h.i32(base);
                h.u8(r as u8);
            }
        }
        h.u8(self.basement as u8);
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
        // The land is the world's shape: set by the world seed alone, never by the dice.
        let mut rng = app.fixed_stream(Self::NAME);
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
            ..LandConfig::rift_coast()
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
    fn the_default_is_a_small_patch_with_a_brook_running_through() {
        let l = Land::generate(LandConfig::default(), &mut Rng::from_seed(6));
        let n = l.size();
        let across = n * l.config.cell_m as usize;
        assert!((400..=600).contains(&across), "{across} m across");
        // The brook comes in at the north edge and leaves at the south, flowing all year.
        let inlet = (0..n * n)
            .find(|&i| l.has(i, flag::INLET))
            .expect("an inlet");
        assert_eq!(inlet / n, 0);
        let out = l.outlets();
        let brook = |i: usize| l.water.is(i, water::kind::STREAM);
        assert!(brook(inlet));
        assert!(
            out.iter()
                .any(|&i| brook(i) && !l.water.is(i, water::kind::SEASONAL))
        );
        let top = *l.elevation.iter().max().unwrap();
        let low = *l.elevation.iter().min().unwrap();
        assert!(
            (1_000..6_000).contains(&(top - low)),
            "relief {} cm",
            top - low
        );
    }

    #[test]
    fn the_valley_preset_has_a_stream_out_the_south() {
        let l = Land::generate(LandConfig::valley(), &mut Rng::from_seed(6));
        let n = l.size();
        assert!(n * l.config.cell_m as usize <= 3_000, "a few km at most");
        assert!((0..n * n).all(|i| !l.is_sea(i)));
        // The middle of the south edge is lower than the ridges on either side.
        let low = (0..n)
            .map(|x| l.elevation[l.index(x, n - 1)])
            .min()
            .unwrap();
        let west = l.elevation[l.index(0, n / 2)];
        let east = l.elevation[l.index(n - 1, n / 2)];
        assert!(
            west > low + 3_000 && east > low + 3_000,
            "{low} {west} {east}"
        );
        let kinds: std::collections::BTreeSet<_> = l.rock.iter().collect();
        assert!(kinds.len() >= 3, "{kinds:?}");
    }

    #[test]
    fn the_rift_floor_has_a_fault_scarp_ash_hills_and_a_lake() {
        let l = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let n = l.size();
        assert!((0..n * n).any(|i| l.has(i, flag::FAULT)));
        // Ash beds (tuff) come to the surface on the floor.
        let tuff = l.rock.iter().filter(|&&r| r == rock::Rock::Tuff).count();
        assert!(tuff > n * n / 10, "tuff cells {tuff}");
        // The uplifted shoulder west of the fault stands above the floor east of it.
        let west = l.elevation[l.index(n / 10, n / 2)];
        let east = l.elevation[l.index(n * 3 / 4, n / 2)];
        assert!(west > east, "{west} {east}");
        // Water gathers in the low ground at the foot of the scarp.
        assert!((0..n * n).any(|i| l.water.is(i, water::kind::POND)));
    }

    #[test]
    fn the_rift_shore_is_gentle_ground_with_no_fault() {
        for seed in 1..4 {
            let l = Land::generate(LandConfig::rift_shore(), &mut Rng::from_seed(seed));
            let n = l.size();
            assert_eq!(n, 48);
            assert!(!(0..n * n).any(|i| l.has(i, flag::FAULT)));
            let h: Vec<f64> = (0..n * n).map(|i| l.height_m(i)).collect();
            let lo = h.iter().copied().fold(f64::MAX, f64::min);
            let hi = h.iter().copied().fold(f64::MIN, f64::max);
            assert!(hi - lo < 15.0, "seed {seed}: {lo:.1} to {hi:.1} m");
            // Nowhere a cliff: no step between neighbours steeper than about 1 in 1.
            let steep = (0..n * n).filter(|&i| l.slope(i) > 1.0).count();
            assert_eq!(steep, 0, "seed {seed}");
            // The brook comes in from the north.
            assert!((0..n * n).any(|i| l.water.is(i, water::kind::STREAM)));
        }
    }

    #[test]
    fn the_north_shore_is_granite_knolls_by_a_lake() {
        let l = Land::generate(LandConfig::north_shore(), &mut Rng::from_seed(5));
        let n = l.size();
        assert!(!(0..n * n).any(|i| l.has(i, flag::FAULT)));
        assert!(l.rock.contains(&rock::Rock::Granite));
        assert!((0..n * n).any(|i| l.water.is(i, water::kind::POND)));
        // The ice hollowed a rock basin: the lake is deep enough that winter ice leaves water
        // under it.
        let deepest = l.water.depth.iter().copied().max().unwrap();
        assert!(deepest > 500, "deepest water {deepest} cm");
    }

    #[test]
    fn the_sandbox_has_its_lake_brook_island_beach_and_bog() {
        let l = Land::generate(LandConfig::sandbox(), &mut Rng::from_seed(1));
        let n = l.size();
        let cells = 0..n * n;
        let deep = cells.clone().filter(|&i| l.water.depth[i] >= 300).count();
        assert!(deep > 100, "{deep} cells of deep lake");
        assert!(cells.clone().any(|i| l.water.is(i, water::kind::STREAM)));
        // The island stands dry in the lake's east end.
        let isle = l.index(
            (0.80 * (n - 1) as f64) as usize,
            (0.70 * (n - 1) as f64) as usize,
        );
        assert_eq!(l.water.depth[isle], 0, "island under water");
        let kinds: Vec<_> = cells.map(|i| l.soil.kind[i]).collect();
        assert!(kinds.contains(&soil::SoilKind::Sand), "no beach");
        assert!(kinds.contains(&soil::SoilKind::Peat), "no bog");
    }

    #[test]
    fn the_rift_scarp_shows_its_lava_and_ash_beds() {
        let l = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let n = l.size();
        // The surface rock is the top of what lies under it.
        let same = (0..n * n)
            .filter(|&i| l.rock_at(i, l.elevation[i]) == Some(l.rock[i]))
            .count();
        assert!(same * 10 > n * n * 9, "{same} of {}", n * n);
        assert_eq!(l.rock_at(0, l.elevation[0] + 1), None);
        // Down the shoulder's face at the fault: lava and ash in bands: two flows with an ash bed between.
        let i = (0..n * n)
            .filter(|&i| l.has(i, flag::FAULT))
            .max_by_key(|&i| l.elevation[i])
            .unwrap();
        let mut bands = vec![];
        for k in 0..400 {
            let h = l.elevation[i] - k * 10;
            let r = l.rock_at(i, h).unwrap();
            if bands.last() != Some(&r) {
                bands.push(r);
            }
        }
        let count = |r: Rock| bands.iter().filter(|&&b| b == r).count();
        assert!(
            count(Rock::Basalt) >= 2 && count(Rock::Tuff) >= 1,
            "{bands:?}"
        );
    }

    #[test]
    fn every_land_cell_drains_somewhere() {
        let l = small(4);
        let g = grid::Grid { n: l.size() };
        let h: Vec<f64> = (0..g.len()).map(|i| l.height_m(i)).collect();
        let outlets: Vec<usize> = (0..g.len()).filter(|&i| l.has(i, flag::OUTLET)).collect();
        let d = grid::drain(g, &h, &outlets);
        assert_eq!(d.order.len(), g.len());
    }
}
