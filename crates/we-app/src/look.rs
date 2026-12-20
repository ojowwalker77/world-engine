//! What the iso renderer is told about one recorded day: ground heights, water, the share of
//! each soil, the plants and the sun. Plain data, no GPU, so it is tested without a graphics card.
//!
//! Everything comes from the sim's own numbers. The sim keeps plants as cover per kind per
//! cell, not as single plants, so the plants here are drawn from that cover: as many as the
//! kind's crowns at their age fill the covered share, set down at places fixed by the seed,
//! the cell and the kind (the sim does not say where in a cell a plant stands).

use we_iso::{CHUNK_METRES, CHUNK_TEXELS, Chunk, MAX_PLANTS, Plant, SOILS};
use we_scene::{Day, Scene, water_class};
use we_world::land::Rock;
use we_world::life::plants::{ALL, Kind, Layer};
use we_world::weather::DAYS_PER_YEAR;

/// How one of the eight soils is painted: by TreeGen from a ground preset and kind of earth, or
/// in code (snow and ice, which TreeGen has no ground for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoilPaint {
    Ground(&'static str, Option<&'static str>),
    Snow,
    Ice,
}

/// The eight soils of the open seasons, in the order the chunks share them out.
pub const SUMMER_SOILS: [SoilPaint; SOILS] = [
    SoilPaint::Ground("meadow", None),         // green grass layer
    SoilPaint::Ground("pasture", None),        // grass gone dry
    SoilPaint::Ground("woodland", None),       // litter under trees
    SoilPaint::Ground("alpine", None),         // heath and moss
    SoilPaint::Ground("dirt", None),           // bare earth
    SoilPaint::Ground("dirt", Some("gravel")), // rock at the surface
    SoilPaint::Ground("dirt", Some("sand")),   // shore
    SoilPaint::Ground("dirt", Some("mud")),    // marsh
];

/// On a day with snow or ice anywhere: green grass gives its place to ice, marsh mud to snow
/// (green grass and open mud do not show in a northern winter; what there is reads as dry grass
/// and bare earth).
pub const WINTER_SOILS: [SoilPaint; SOILS] = [
    SoilPaint::Ice,
    SoilPaint::Ground("pasture", None),
    SoilPaint::Ground("woodland", None),
    SoilPaint::Ground("alpine", None),
    SoilPaint::Ground("dirt", None),
    SoilPaint::Ground("dirt", Some("gravel")),
    SoilPaint::Ground("dirt", Some("sand")),
    SoilPaint::Snow,
];

/// Snow, as the water it holds, that hides the ground completely: about 8 cm of fresh snow.
const SNOW_COVERS_MM: f64 = 25.0;
/// Snow, mm of water, to one metre deep (snow lying a while weighs about 300 kg/m³).
const SNOW_MM_PER_M: f64 = 300.0;
/// Metres along the edge of the renderer's window kept clear of plants.
const EDGE_CLEAR_M: f64 = 8.0;
/// Metres from the land's edge to the edge of the window: the cut side and its foot.
const SIDE_M: f64 = 4.0;
/// Metres the cut side reaches out while it falls to the foot; the rest is flat foot.
pub const SIDE_SLOPE_M: f64 = 3.67;
/// The foot lies this far below the land's lowest ground, metres.
pub const FOOT_BELOW_M: f64 = 4.0;
/// Ice that reads as a frozen surface rather than open water, cm.
const ICE_SHOWS_CM: f64 = 3.0;

/// The TreeGen species that stands for a sim kind, or none for kinds drawn as turf or soil.
pub fn treegen_species(kind: Kind) -> Option<&'static str> {
    use Kind::*;
    Some(match kind {
        Grass | StarGrass | GuineaGrass | WireGrass | SaltGrass | Moss | PeatMoss => return None,
        Reed => "Common Reed",
        RedOatGrass => "Kangaroo Grass",
        Sedge | Papyrus => "Common Bulrush",
        Shrub => "Blackthorn",
        Oak => "English Oak",
        Willow => "Goat Willow",
        Acacia | WhistlingThorn | Commiphora => "Flat-top Acacia",
        FeverTree => "Fever Tree",
        SodomApple | Leleshwa | Croton | ToothbrushBush | RaisinBush => "Big Sagebrush",
        Aloe | Sansevieria | Candelabra => "Aloe Vera",
        DoumPalm => "Doum Palm",
        SycamoreFig => "Moreton Bay Fig",
        DesertDate => "Camel Thorn",
        ScotsPine => "Scots Pine",
        NorwaySpruce => "Norway Spruce",
        Birch => "Silver Birch",
        Heather => "Common Heather",
        Bilberry => "Bilberry",
        BogSedge => "Cotton Grass",
    })
}

/// How a kind looks on this day: how far its leaves are out and whether they are turning.
/// Plants of one kind in one look share one grown model, scaled to each plant's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Look {
    pub kind: Kind,
    /// 0 bare to 4 in full leaf.
    pub leaves: u8,
    pub turning: bool,
    /// Snow lies on its branches.
    pub snow: bool,
}

/// Turf of three greennesses: lush, curing, dry.
pub const TURF_DRYNESS: [f64; 3] = [0.05, 0.45, 0.85];

/// One plant to set down, before the renderer has numbered its species.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub look: Option<Look>,
    /// Which turf, when `look` is none.
    pub turf: u8,
    pub x: f32,
    pub z: f32,
    pub y: f32,
    /// Of the full-grown model.
    pub scale: f32,
    pub heading: u32,
    pub tint: f32,
}

/// The whole view of one day.
pub struct View {
    /// The window's first chunk.
    pub origin: (i32, i32),
    pub chunks: Vec<Chunk>,
    /// Plants by chunk, the same order as `chunks`, before species numbers are known.
    pub placed: Vec<Vec<Placed>>,
    pub looks: Vec<Look>,
    pub turfs: Vec<u8>,
    /// How each of the eight soils is painted on this day.
    pub soils: [SoilPaint; SOILS],
    pub centre: [f64; 3],
    /// Metres from one side of the land to the other.
    pub span: f64,
    /// Where the land shown lies in the window.
    pub ground: Ground,
}

/// Where the sim's land lies in the renderer's window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// The land shown, in the sim's metres (cell centres at `c * cell`), the same on both
    /// axes: edge cells that do not fit the window are left out.
    pub shown: (f64, f64),
    /// Window metres = sim metres + shift.
    pub shift: f64,
}

impl Ground {
    /// A spot in the sim's metres as the view draws it, in window metres; none on edge cells
    /// the view leaves out.
    pub fn onto(&self, x: f32, z: f32) -> Option<(f32, f32)> {
        let (a, b) = (self.shown.0 as f32, self.shown.1 as f32);
        let shift = self.shift as f32;
        (x >= a && x <= b && z >= a && z <= b).then_some((x + shift, z + shift))
    }
}

fn hash(mut h: u64) -> u64 {
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
    h ^ (h >> 33)
}

/// A number in 0..1 fixed by its inputs.
fn unit(seed: u64, a: u64, b: u64, c: u64) -> f32 {
    let h = hash(seed ^ hash(a ^ hash(b.wrapping_mul(0x9e3779b97f4a7c15) ^ hash(c))));
    (h >> 40) as f32 / (1u64 << 24) as f32
}

struct Field<'a> {
    scene: &'a Scene,
}

impl Field<'_> {
    fn at(&self, r: i64, c: i64) -> usize {
        let n = self.scene.size as i64;
        (r.clamp(0, n - 1) * n + c.clamp(0, n - 1)) as usize
    }

    /// Bilinear over cell centres, which sit at (c * cell, r * cell).
    fn sample(&self, x: f64, z: f64, f: impl Fn(usize) -> f64) -> f64 {
        let cell = self.scene.cell_m as f64;
        let (u, v) = (x / cell, z / cell);
        let (c, r) = (u.floor() as i64, v.floor() as i64);
        let (fu, fv) = (u - c as f64, v - r as f64);
        let a = f(self.at(r, c)) * (1.0 - fu) + f(self.at(r, c + 1)) * fu;
        let b = f(self.at(r + 1, c)) * (1.0 - fu) + f(self.at(r + 1, c + 1)) * fu;
        a * (1.0 - fv) + b * fv
    }
}

/// Where on the land the sun stands: radians above the horizon, and from south towards east
/// (+z towards +x). `day` counts from the start of the sim's year, `hour` is local sun time.
pub fn sun(latitude: f64, day: u32, hour: f64) -> (f32, f32) {
    use std::f64::consts::PI;
    let phi = latitude.to_radians();
    let year = (day % DAYS_PER_YEAR) as f64 / DAYS_PER_YEAR as f64 * 365.0;
    let decl = 23.44f64.to_radians() * (2.0 * PI * (284.0 + year) / 365.0).sin();
    let ha = ((hour - 12.0) * 15.0).to_radians();
    let up = phi.sin() * decl.sin() + phi.cos() * decl.cos() * ha.cos();
    let east = -decl.cos() * ha.sin();
    let north = phi.cos() * decl.sin() - phi.sin() * decl.cos() * ha.cos();
    (up.clamp(-1.0, 1.0).asin() as f32, east.atan2(-north) as f32)
}

/// The rock at height `h` (metres) under cell `i`: the first bed whose base lies below `h`,
/// else the basement.
pub fn rock_at(scene: &Scene, i: usize, h: f64) -> Rock {
    scene.beds[i]
        .iter()
        .find(|&&(base, _)| h >= base as f64)
        .map_or(scene.basement, |&(_, r)| r)
}

/// How a rock bed shows on the land's cut sides, from the soils every season paints: hard
/// crystalline rock as gravel, the sandy and ashy rocks as sand, clay and shale as bare earth.
pub fn side_paint(rock: Rock) -> SoilPaint {
    match rock {
        Rock::Granite | Rock::Basalt | Rock::Limestone => SoilPaint::Ground("dirt", Some("gravel")),
        Rock::Sandstone | Rock::Alluvium | Rock::Tuff | Rock::Evaporite => {
            SoilPaint::Ground("dirt", Some("sand"))
        }
        Rock::Shale => SoilPaint::Ground("dirt", None),
    }
}

/// Set one texel's soil shares from weights: scaled to add up to 255, rounding leftovers to
/// the strongest soil.
fn put_shares(soil: &mut [u8], t: usize, tx: usize, ty: usize, weights: [f64; SOILS]) {
    let sum: f64 = weights.iter().map(|v| v.max(0.0)).sum::<f64>().max(1e-9);
    let top = (0..SOILS)
        .max_by(|&a, &b| weights[a].total_cmp(&weights[b]))
        .unwrap_or(0);
    let mut shares = [0i32; SOILS];
    for (l, v) in weights.iter().enumerate() {
        shares[l] = (v.max(0.0) / sum * 255.0).floor() as i32;
    }
    shares[top] += 255 - shares.iter().sum::<i32>();
    for (l, &share) in shares.iter().enumerate() {
        soil[((l / 4) * t * t + ty * t + tx) * 4 + l % 4] = share as u8;
    }
}

/// Build the view of one recorded day. `seed` fixes where in each cell the plants stand.
pub fn build(scene: &Scene, day: &Day, seed: u64) -> View {
    let n = scene.size;
    let cell = scene.cell_m as f64;
    let field = Field { scene };
    let month = day.month as usize % 12;
    let frame = scene.frame(day);
    let plants = day.plants.as_deref();
    let unpack = |r: &we_scene::Rle| {
        let mut v: Vec<u8> = r.iter().collect();
        v.resize(n * n, 0);
        v
    };
    let cover: Vec<Vec<u8>> = match plants {
        Some(p) => p.cover.iter().map(unpack).collect(),
        None => vec![vec![0; n * n]; ALL.len()],
    };
    let age: Vec<Vec<u8>> = match plants {
        Some(p) => p.age.iter().map(unpack).collect(),
        None => vec![vec![0; n * n]; ALL.len()],
    };
    let layer_cover = |i: usize, layer: Layer| -> f64 {
        ALL.iter()
            .filter(|k| k.traits().layer == layer)
            .map(|&k| cover[k as usize][i] as f64 / 255.0)
            .sum::<f64>()
            .min(1.0)
    };
    // Snow lying on each cell (mm of water) and ice on its water (cm).
    let snow_mm: Vec<u8> = unpack(&day.snow);
    let ice_cm: Vec<u8> = unpack(&day.ice);
    let snow_cover = |i: usize| (snow_mm[i] as f64 / SNOW_COVERS_MM).min(1.0);
    // Open water's surface on each cell, or none.
    let water: Vec<Option<f32>> = (0..n * n)
        .map(|i| {
            let class = frame[i * 4 + 1];
            let depth = scene.level[i][month] as f32 / 100.0;
            (class >= water_class::OPEN && depth > 0.0).then(|| scene.height[i] + depth)
        })
        .collect();
    // A lake's surface reaches as far as the ground stays below it: the shore follows the
    // heights, not the cell edges.
    let water_at = |x: f64, z: f64| -> Option<f64> {
        let (c, r) = ((x / cell).round() as i64, (z / cell).round() as i64);
        let mut best: Option<f64> = None;
        for dr in -1..=1 {
            for dc in -1..=1 {
                if let Some(w) = water[field.at(r + dr, c + dc)] {
                    best = Some(best.map_or(w as f64, |b: f64| b.max(w as f64)));
                }
            }
        }
        best
    };
    let ground_at = |x: f64, z: f64| field.sample(x, z, |i| scene.height[i] as f64);
    // Ice on the water nearest a spot, the same way the water's surface reaches its shore.
    let ice_at = |x: f64, z: f64| -> f64 {
        let (c, r) = ((x / cell).round() as i64, (z / cell).round() as i64);
        let mut best = 0u8;
        for dr in -1..=1 {
            for dc in -1..=1 {
                let i = field.at(r + dr, c + dc);
                if water[i].is_some() {
                    best = best.max(ice_cm[i]);
                }
            }
        }
        best as f64
    };
    let winter = (0..n * n)
        .any(|i| snow_mm[i] > 0 || (water[i].is_some() && ice_cm[i] as f64 >= ICE_SHOWS_CM));
    let soils = if winter { WINTER_SOILS } else { SUMMER_SOILS };

    let cm = CHUNK_METRES as f64;
    // The renderer always holds a full window of chunks. The land sits in its middle as a block
    // cut out of the ground: its sides slope steeply down to a flat foot a little below the
    // land's lowest point, and show the sim's rock beds at each height. Where the land and its
    // sides would not fit the window, rings of edge cells are left out.
    let win = we_iso::WINDOW_CHUNKS as i32;
    let win_m = win as f64 * cm;
    let ring = (((n as f64 * cell + 2.0 * SIDE_M - win_m) / (2.0 * cell))
        .ceil()
        .max(0.0) as usize)
        .min(n.saturating_sub(2) / 2);
    // The land shown, in the sim's metres (cell centres sit at c * cell): whole cells.
    let (a, b) = (
        (ring as f64 - 0.5) * cell,
        ((n - 1 - ring) as f64 + 0.5) * cell,
    );
    let chunks_per_side = ((b - a + 2.0 * SIDE_M) / cm).ceil().max(1.0) as i32;
    let o = -(win - chunks_per_side).max(0) / 2;
    // Window metres = sim metres + shift, with the land in the middle of the window.
    let shift = o as f64 * cm + (win_m - (b - a)) / 2.0 - a;
    let plinth = scene.height.iter().copied().fold(f32::MAX, f32::min) as f64 - FOOT_BELOW_M;
    let t = CHUNK_TEXELS as usize;

    // Plants first: each chunk also needs its neighbours'.
    let mut placed: Vec<Vec<Placed>> = vec![Vec::new(); (win * win) as usize];
    let mut looks: Vec<Look> = Vec::new();
    let mut turfs: Vec<u8> = Vec::new();
    // Which chunk of the window a spot (window metres) lies in.
    let chunk_of = |x: f32, z: f32| -> Option<usize> {
        let (i, j) = (
            (x as f64 / cm).floor() as i32 - o,
            (z as f64 / cm).floor() as i32 - o,
        );
        (i >= 0 && j >= 0 && i < win && j < win).then(|| (j * win + i) as usize)
    };
    let cell_area = cell * cell;
    // Light near the edge of the renderer's window has too few neighbours to settle, and
    // crowns there come out pale and smeared: plants keep their crown a little way inside.
    let (lo, hi) = (
        (o as f64 * cm + EDGE_CLEAR_M) as f32,
        ((o + win) as f64 * cm - EDGE_CLEAR_M) as f32,
    );
    // A plant's crown also stays on the land shown, clear of its cut sides (sim metres).
    let inside = |x: f32, z: f32, reach: f32| {
        let (wx, wz) = ((x as f64 + shift) as f32, (z as f64 + shift) as f32);
        let on_land = |v: f32| v as f64 - reach as f64 >= a && v as f64 + reach as f64 <= b;
        wx - reach >= lo
            && wz - reach >= lo
            && wx + reach <= hi
            && wz + reach <= hi
            && on_land(x)
            && on_land(z)
    };
    for r in 0..n {
        for c in 0..n {
            let i = r * n + c;
            for &kind in ALL.iter() {
                let share = cover[kind as usize][i] as f64 / 255.0;
                if share <= 0.0 || treegen_species(kind).is_none() {
                    continue;
                }
                let tr = kind.traits();
                let tree = tr.layer == Layer::Canopy;
                // Low plants under deep snow are hidden.
                if !tree && snow_mm[i] as f64 / SNOW_MM_PER_M > tr.tall_m * 0.7 {
                    continue;
                }
                let years = age[kind as usize][i] as f64;
                let grown = (years / (years + tr.half_grown_years)).clamp(0.2, 1.0);
                let crown = std::f64::consts::FRAC_PI_4 * (tr.wide_m * grown).powi(2);
                // Small plants stand in clumps: at most a dozen of a kind on a cell.
                let want = share * cell_area / crown.max(0.05);
                let (count_f, clump) = if want > 12.0 {
                    (12.0, (want / 12.0).sqrt())
                } else {
                    (want, 1.0)
                };
                let k = kind as u64;
                let whole = count_f.floor() as u32
                    + (unit(seed, i as u64, k, 999) < count_f.fract() as f32) as u32;
                let (leaves, turning) = plants
                    .map(|p| (p.leafing[kind as usize], p.turning[kind as usize]))
                    .unwrap_or((255, false));
                let look = Look {
                    kind,
                    leaves: (leaves as u16 * 4 / 255) as u8,
                    turning,
                    snow: snow_cover(i) > 0.3,
                };
                for m in 0..whole as u64 {
                    let x =
                        ((c as f64 - 0.5 + unit(seed, i as u64, k, 2 * m) as f64) * cell) as f32;
                    let z = ((r as f64 - 0.5 + unit(seed, i as u64, k, 2 * m + 1) as f64) * cell)
                        as f32;
                    let y = ground_at(x as f64, z as f64);
                    let wet = matches!(kind, Kind::Reed | Kind::Papyrus | Kind::Sedge);
                    if !wet && water_at(x as f64, z as f64).is_some_and(|w| w > y) {
                        continue;
                    }
                    let reach = (tr.wide_m * grown * clump) as f32 / 2.0 + 1.0;
                    if !inside(x, z, reach) {
                        continue;
                    }
                    let Some(ch) = chunk_of((x as f64 + shift) as f32, (z as f64 + shift) as f32)
                    else {
                        continue;
                    };
                    if !looks.contains(&look) {
                        looks.push(look);
                    }
                    let vary = 0.85 + 0.3 * unit(seed, i as u64, k, 1000 + m);
                    placed[ch].push(Placed {
                        look: Some(look),
                        turf: 0,
                        x: (x as f64 + shift) as f32,
                        y: y as f32,
                        z: (z as f64 + shift) as f32,
                        scale: (grown * clump * vary as f64) as f32,
                        heading: (hash(seed ^ (i as u64) << 8 ^ k << 20 ^ m) % 8) as u32,
                        tint: unit(seed, i as u64, k, 5000 + m),
                    });
                }
            }
            // The grass layer as turf: about one 3 m round piece per 6 m² it covers.
            let grass = plants
                .map(|_| frame[i * 4] as f64 / 255.0)
                .unwrap_or(0.0)
                .min(1.0 - layer_cover(i, Layer::Canopy) * 0.5);
            let green = frame[i * 4 + 3] as f64 / 255.0;
            // Turf is hidden under snow.
            let want = grass * cell_area / 6.0 * (snow_cover(i) < 0.5) as u8 as f64;
            let whole =
                want.floor() as u32 + (unit(seed, i as u64, 77, 999) < want.fract() as f32) as u32;
            let turf = if green > 0.66 {
                0
            } else if green > 0.33 {
                1
            } else {
                2
            };
            for m in 0..whole as u64 {
                let x = ((c as f64 - 0.5 + unit(seed, i as u64, 77, 2 * m) as f64) * cell) as f32;
                let z =
                    ((r as f64 - 0.5 + unit(seed, i as u64, 77, 2 * m + 1) as f64) * cell) as f32;
                let y = ground_at(x as f64, z as f64);
                if water_at(x as f64, z as f64).is_some_and(|w| w > y) {
                    continue;
                }
                if !inside(x, z, 2.5) {
                    continue;
                }
                let Some(ch) = chunk_of((x as f64 + shift) as f32, (z as f64 + shift) as f32)
                else {
                    continue;
                };
                if !turfs.contains(&turf) {
                    turfs.push(turf);
                }
                placed[ch].push(Placed {
                    look: None,
                    turf,
                    x: (x as f64 + shift) as f32,
                    y: y as f32,
                    z: (z as f64 + shift) as f32,
                    scale: 1.0,
                    heading: (hash(seed ^ (i as u64) << 8 ^ m) % 8) as u32,
                    tint: unit(seed, i as u64, 77, 5000 + m),
                });
            }
        }
    }
    // A chunk holds at most MAX_PLANTS: thin evenly, turf first.
    for p in placed.iter_mut() {
        if p.len() > MAX_PLANTS {
            p.sort_by_key(|q| q.look.is_some());
            let drop = p.len() - MAX_PLANTS;
            p.drain(..drop);
        }
    }
    looks.sort();
    turfs.sort();

    let mut chunks = Vec::new();
    for cj in o..o + win {
        for ci in o..o + win {
            let mut heights = vec![0f32; t * t * 2];
            let mut soil = vec![0u8; 2 * t * t * 4];
            for ty in 0..t {
                for tx in 0..t {
                    // This texel in sim metres.
                    let x = ci as f64 * cm + (tx as f64 + 0.5) * cm / t as f64 - shift;
                    let z = cj as f64 * cm + (ty as f64 + 0.5) * cm / t as f64 - shift;
                    let out = (a - x).max(x - b).max(a - z).max(z - b);
                    if out > 0.0 {
                        // The cut side: steeply down from the land's edge to the foot.
                        let (ex, ez) = (x.clamp(a, b), z.clamp(a, b));
                        let top = ground_at(ex, ez);
                        let h = top + (plinth - top) * (out / SIDE_SLOPE_M).min(1.0);
                        heights[(ty * t + tx) * 2] = h as f32;
                        heights[(ty * t + tx) * 2 + 1] = (h - 20.0) as f32;
                        // Each rock's share, blended between the nearest cells so a bed's
                        // edge runs smoothly along the side.
                        let mut shares = [0f64; SOILS];
                        for (l, &paint) in soils.iter().enumerate() {
                            shares[l] = field.sample(ex, ez, |i| {
                                (side_paint(rock_at(scene, i, h)) == paint) as u8 as f64
                            });
                        }
                        put_shares(&mut soil, t, tx, ty, shares);
                        continue;
                    }
                    let g = ground_at(x, z);
                    let w = water_at(x, z);
                    let s = |f: &dyn Fn(usize) -> f64| field.sample(x, z, f);
                    let snow = s(&|i| snow_cover(i));
                    // Water frozen over reads as ground at the ice's surface.
                    let frozen = w.is_some_and(|w| w > g) && ice_at(x, z) >= ICE_SHOWS_CM;
                    let (g, w) = match (frozen, w) {
                        (true, Some(w)) => (w, None),
                        _ => (g, w),
                    };
                    heights[(ty * t + tx) * 2] = g as f32;
                    // Far from water the level lies deep below ground.
                    heights[(ty * t + tx) * 2 + 1] = w.unwrap_or(g - 20.0) as f32;
                    let mut weights = [0.0f64; SOILS];
                    let slot = |p: SoilPaint| soils.iter().position(|&q| q == p);
                    if frozen {
                        weights[slot(SoilPaint::Ice).expect("winter has ice")] = 1.0 - snow;
                        weights[slot(SoilPaint::Snow).expect("winter has snow")] = snow;
                    } else {
                        let grass = s(&|i| frame[i * 4] as f64 / 255.0);
                        let green = s(&|i| frame[i * 4 + 3] as f64 / 255.0);
                        let trees = s(&|i| layer_cover(i, Layer::Canopy));
                        let heath = s(&|i| {
                            (cover[Kind::Heather as usize][i] as f64
                                + cover[Kind::Bilberry as usize][i] as f64
                                + cover[Kind::Moss as usize][i] as f64)
                                / 255.0
                        });
                        let rock = s(&|i| scene.outcrop[i] as u8 as f64);
                        let marsh = s(&|i| {
                            (water_class::MARSH..water_class::SALT).contains(&frame[i * 4 + 1])
                                as u8 as f64
                        });
                        let shore = w.map_or(0.0, |w| (1.0 - (g - w) / 0.6).clamp(0.0, 1.0));
                        let bare = (1.0 - grass - trees - heath).max(0.0);
                        weights = [
                            grass * green,
                            grass * (1.0 - green),
                            trees,
                            heath,
                            bare * 0.6 + 0.02,
                            rock * 1.5,
                            shore * 1.5,
                            marsh,
                        ];
                        if winter {
                            // Green grass shows as dry, marsh as bare earth; snow over all.
                            weights[1] += std::mem::take(&mut weights[0]);
                            weights[4] += std::mem::take(&mut weights[7]);
                            let sum: f64 = weights.iter().sum();
                            for v in weights.iter_mut() {
                                *v *= 1.0 - snow;
                            }
                            weights[7] = snow * sum;
                        }
                    }
                    put_shares(&mut soil, t, tx, ty, weights);
                }
            }
            chunks.push(Chunk {
                i: ci,
                j: cj,
                heights,
                soil,
                plants: Vec::new(),
                around: Vec::new(),
            });
        }
    }
    let mid = (a + b) / 2.0;
    View {
        origin: (o, o),
        chunks,
        placed,
        looks,
        turfs,
        soils,
        centre: [mid + shift, ground_at(mid, mid), mid + shift],
        span: b - a,
        ground: Ground {
            shown: (a, b),
            shift,
        },
    }
}

impl View {
    /// Give every plant its species number and hand each chunk its own and its neighbours'.
    pub fn plant(&mut self, look_species: &[u32], turf_species: &[u32]) {
        let side = (self.chunks.len() as f64).sqrt() as i32;
        let number = |p: &Placed| -> Plant {
            let species = match p.look {
                Some(l) => look_species[self.looks.binary_search(&l).expect("every look is grown")],
                None => {
                    turf_species[self
                        .turfs
                        .binary_search(&p.turf)
                        .expect("every turf is grown")]
                }
            };
            Plant {
                x: p.x,
                y: p.y,
                z: p.z,
                scale: p.scale,
                species,
                heading: p.heading,
                tint: p.tint,
            }
        };
        let own: Vec<Vec<Plant>> = self
            .placed
            .iter()
            .map(|v| v.iter().map(number).collect())
            .collect();
        for (k, chunk) in self.chunks.iter_mut().enumerate() {
            let (ci, cj) = (k as i32 % side, k as i32 / side);
            chunk.plants = own[k].clone();
            chunk.around.clear();
            for dj in -1..=1 {
                for di in -1..=1 {
                    let (i, j) = (ci + di, cj + dj);
                    if (di, dj) != (0, 0) && i >= 0 && j >= 0 && i < side && j < side {
                        chunk
                            .around
                            .extend_from_slice(&own[(j * side + i) as usize]);
                    }
                }
            }
        }
    }
}

/// The TreeGen recipe for a kind's look: its full height, and leaves as the sim has them.
pub fn recipe(look: Look) -> Vec<(&'static str, we_iso::Setting)> {
    use we_iso::Setting::*;
    let tr = look.kind.traits();
    let tree = tr.layer == Layer::Canopy;
    let mut s = vec![
        ("detail", Text("balanced".into())),
        ("resolution", Number(if tree { 1024.0 } else { 512.0 })),
        ("height", Number(tr.tall_m)),
    ];
    if look.turning {
        s.push(("autumn", Number(0.8)));
        // Northern birch and willow turn gold, not the red of the species' default.
        if matches!(look.kind, Kind::Birch | Kind::Willow) {
            s.push(("autumnColour", Text("#d9a12a".into())));
        }
    }
    if !tree && look.kind != Kind::Heather && (look.snow || look.leaves == 0) {
        // Low plants out of leaf or in snow stand as dry straw.
        s.push(("leaf", Text("#a68a55".into())));
        s.push(("tips", Text("#cdb98a".into())));
    } else if look.snow {
        s.push(("habit", Text("snow".into())));
        if look.leaves == 0 {
            s.push(("density", Number(0.0)));
        }
    } else if look.leaves == 0 && tree {
        s.push(("habit", Text("winter".into())));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{WorldSpec, grow};

    fn shore() -> crate::world::Grown {
        grow(WorldSpec {
            seed: 5,
            land: 48,
            days: 120,
            ..WorldSpec::default()
        })
    }

    #[test]
    fn every_kind_with_a_model_names_a_real_treegen_species() {
        let names = we_iso::species_names();
        for &k in ALL.iter() {
            if let Some(s) = treegen_species(k) {
                assert!(names.iter().any(|n| n == s), "{k:?} -> {s}");
            }
        }
    }

    #[test]
    fn soils_add_up_and_chunks_cover_the_land() {
        let g = shore();
        let v = build(&g.scene, &g.day, 1);
        let t = CHUNK_TEXELS as usize;
        let side = (v.chunks.len() as f64).sqrt() as usize;
        assert_eq!(side * side, v.chunks.len());
        assert!(side as f64 * CHUNK_METRES as f64 >= v.span);
        for c in &v.chunks {
            assert_eq!(c.heights.len(), t * t * 2);
            for p in 0..t * t {
                let sum: u32 = (0..SOILS)
                    .map(|l| c.soil[((l / 4) * t * t + p) * 4 + l % 4] as u32)
                    .sum();
                assert_eq!(sum, 255);
            }
        }
    }

    #[test]
    fn the_land_is_cut_down_to_a_foot_showing_its_rock() {
        let g = grow(WorldSpec {
            seed: 5,
            days: 1,
            sandbox: true,
            ..WorldSpec::default()
        });
        let v = build(&g.scene, &g.day, 1);
        let t = CHUNK_TEXELS as usize;
        let win = we_iso::WINDOW_CHUNKS as usize;
        let foot = g.scene.height.iter().copied().fold(f32::MAX, f32::min) - FOOT_BELOW_M as f32;
        let mut rock: Vec<usize> = Rock::ALL
            .iter()
            .map(|&r| v.soils.iter().position(|&q| q == side_paint(r)).unwrap())
            .collect();
        rock.sort();
        rock.dedup();
        // The sandbox fills the window, so its edge cells are left out to make room for the sides.
        assert!(v.span + 2.0 * SIDE_M <= win as f64 * CHUNK_METRES as f64 + 1e-9);
        let row = |j: usize| -> Vec<(f32, [u8; SOILS])> {
            // One row of texels across the whole window, at texel row j of the window.
            (0..win * t)
                .map(|x| {
                    let c = &v.chunks[(j / t) * win + x / t];
                    let p = (j % t) * t + x % t;
                    let mut s = [0u8; SOILS];
                    for (l, v) in s.iter_mut().enumerate() {
                        *v = c.soil[((l / 4) * t * t + p) * 4 + l % 4];
                    }
                    (c.heights[p * 2], s)
                })
                .collect()
        };
        let mid = row(win * t / 2);
        // The window's rim is foot on every side, so the renderer's wrap meets foot.
        assert!((mid[0].0 - foot).abs() < 1e-3 && (mid[mid.len() - 1].0 - foot).abs() < 1e-3);
        assert!(row(0).iter().all(|(h, _)| (h - foot).abs() < 1e-3));
        // From the window's edge in to the land, the side only climbs and shows only rock.
        let side = (SIDE_M * t as f64 / CHUNK_METRES as f64) as usize;
        for w in mid[..side].windows(2) {
            assert!(w[1].0 >= w[0].0);
        }
        for (_, s) in &mid[..side] {
            let on_rock: u32 = rock.iter().map(|&l| s[l] as u32).sum::<u32>();
            assert_eq!(on_rock, 255);
        }
        assert!(mid[side].0 > foot + 1.0);
        // No plant stands on the sides.
        let lo = v.origin.0 as f64 * CHUNK_METRES as f64 + SIDE_M;
        let hi = lo + v.span;
        for p in v.placed.iter().flatten() {
            assert!((lo..=hi).contains(&(p.x as f64)) && (lo..=hi).contains(&(p.z as f64)));
        }
    }

    #[test]
    fn same_world_same_plants_and_trees_follow_cover() {
        let g = shore();
        let a = build(&g.scene, &g.day, 1);
        let b = build(&g.scene, &g.day, 1);
        assert_eq!(a.placed, b.placed);
        let trees: usize = a
            .placed
            .iter()
            .flatten()
            .filter(|p| {
                p.look
                    .is_some_and(|l| l.kind.traits().layer == Layer::Canopy)
            })
            .count();
        let cover: f64 = (0..g.scene.size * g.scene.size)
            .map(|i| {
                ALL.iter()
                    .filter(|k| k.traits().layer == Layer::Canopy)
                    .map(|&k| {
                        g.day
                            .plants
                            .as_ref()
                            .map_or(0, |p| p.cover[k as usize].iter().nth(i).unwrap_or(0))
                            as f64
                    })
                    .sum::<f64>()
            })
            .sum();
        // Trees stand where the sim has tree cover, and none where it has none.
        assert_eq!(trees == 0, cover == 0.0, "{trees} trees for {cover} cover");
        for p in a.placed.iter().flatten() {
            assert!(p.scale > 0.0 && p.scale.is_finite());
            assert!(p.x >= -(g.scene.cell_m as f32) && p.z >= -(g.scene.cell_m as f32));
        }
        assert!(a.placed.iter().all(|c| c.len() <= MAX_PLANTS));
    }

    #[test]
    fn winter_lays_snow_from_the_sim_and_summer_has_none() {
        let snow_slot = 7;
        let snowy = |v: &View| {
            let t = CHUNK_TEXELS as usize;
            v.chunks
                .iter()
                .flat_map(|c| (0..t * t).map(move |p| c.soil[(t * t + p) * 4 + snow_slot % 4]))
                .filter(|&s| s > 128)
                .count()
        };
        let winter = grow(WorldSpec {
            days: 400,
            sandbox: true,
            ..WorldSpec::default()
        });
        let v = build(&winter.scene, &winter.day, 1);
        let lying: u32 = winter.day.snow.iter().map(|s| s as u32).sum();
        assert!(lying > 0, "the sim has snow on day 400");
        assert_eq!(v.soils, WINTER_SOILS);
        assert!(snowy(&v) > 1000, "snow shows on the ground");
        let summer = grow(WorldSpec {
            days: 540,
            sandbox: true,
            ..WorldSpec::default()
        });
        let v = build(&summer.scene, &summer.day, 1);
        assert_eq!(v.soils, SUMMER_SOILS);
    }

    #[test]
    fn birch_turns_gold_and_snow_weighs_on_trees() {
        let turning = Look {
            kind: Kind::Birch,
            leaves: 3,
            turning: true,
            snow: false,
        };
        assert!(recipe(turning).iter().any(|(k, _)| *k == "autumnColour"));
        let snowy = Look {
            kind: Kind::NorwaySpruce,
            leaves: 4,
            turning: false,
            snow: true,
        };
        assert!(
            recipe(snowy)
                .iter()
                .any(|(k, v)| *k == "habit" && *v == we_iso::Setting::Text("snow".into()))
        );
    }

    #[test]
    fn sun_is_south_at_noon_and_low_in_the_northern_winter() {
        let (e_summer, a) = sun(61.0, 172, 12.0);
        let (e_winter, _) = sun(61.0, 355, 12.0);
        assert!(a.abs() < 0.05, "noon sun due south, got {a}");
        assert!(
            (e_summer.to_degrees() - 52.0).abs() < 2.0,
            "{}",
            e_summer.to_degrees()
        );
        assert!(e_winter.to_degrees() < 7.0, "{}", e_winter.to_degrees());
        let (_, afternoon) = sun(61.0, 172, 16.0);
        assert!(afternoon < 0.0, "afternoon sun lies west (towards -x)");
    }
}
