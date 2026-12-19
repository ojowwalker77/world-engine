//! Pictures of the land, for looking at a seed without Godot. A tiny PNG writer (stored, not
//! compressed) so the runner needs no image crate.

use we_world::land::rock::deposit;
use we_world::land::soil::SoilKind;
use we_world::land::water::kind;
use we_world::land::{Land, Rock};
use we_world::life::plants::{ALL, FULL, Kind, Layer, Plants};

fn crc32(d: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

pub fn png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (k, b) in blocks.iter().enumerate() {
        z.push((k + 1 == blocks.len()) as u8);
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut s) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65_521;
        s = (s + a) % 65_521;
    }
    z.extend_from_slice(&((s << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut td = t.to_vec();
        td.extend_from_slice(d);
        out.extend_from_slice(&td);
        out.extend_from_slice(&crc32(&td).to_be_bytes());
    };
    let mut ihdr = (w as u32).to_be_bytes().to_vec();
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

const SEA: [f64; 3] = [46.0, 84.0, 140.0];

/// Light from the north-west, as a multiplier around 1.
fn shade(l: &Land, x: usize, y: usize) -> f64 {
    let n = l.size();
    let e = |x: usize, y: usize| l.elevation[l.index(x, y)] as f64 / 100.0;
    let dx = e((x + 1).min(n - 1), y) - e(x.saturating_sub(1), y);
    let dy = e(x, (y + 1).min(n - 1)) - e(x, y.saturating_sub(1));
    (0.85 - (dx + dy) / (l.config.cell_m as f64 * 3.0)).clamp(0.25, 1.25)
}

fn paint(l: &Land, colour: impl Fn(usize) -> [f64; 3]) -> Vec<u8> {
    let n = l.size();
    png(n, n, &pixels(l, colour))
}

/// The land's cells as RGB pixels, one per cell, hill-shaded, sea in blue.
fn pixels(l: &Land, colour: impl Fn(usize) -> [f64; 3]) -> Vec<u8> {
    let n = l.size();
    let mut img = Vec::with_capacity(n * n * 3);
    for y in 0..n {
        for x in 0..n {
            let i = l.index(x, y);
            let c = if l.is_sea(i) {
                SEA
            } else {
                let s = shade(l, x, y);
                colour(i).map(|v| v * s)
            };
            img.extend(c.map(|v| v.clamp(0.0, 255.0) as u8));
        }
    }
    img
}

/// Height as colour (low green to high pale stone), with hill shading.
pub fn relief(l: &Land) -> Vec<u8> {
    let top = (*l.elevation.iter().max().unwrap()).max(1) as f64;
    let low = (*l.elevation.iter().min().unwrap()).min(0) as f64;
    paint(l, |i| {
        let e = l.elevation[i] as f64;
        if e < 0.0 {
            // Dry land below sea level: a deep basin.
            let t = e / low;
            [150.0 - 40.0 * t, 130.0 - 30.0 * t, 100.0]
        } else {
            let t = e / top;
            [
                95.0 + 140.0 * t,
                135.0 + 70.0 * t - 20.0 * t * t,
                75.0 + 140.0 * t,
            ]
        }
    })
}

/// Surface rock, with hill shading.
pub fn rock(l: &Land) -> Vec<u8> {
    paint(l, |i| match l.rock[i] {
        Rock::Granite => [196.0, 120.0, 132.0],
        Rock::Sandstone => [226.0, 160.0, 86.0],
        Rock::Shale => [112.0, 112.0, 134.0],
        Rock::Limestone => [226.0, 222.0, 196.0],
        Rock::Basalt => [58.0, 56.0, 60.0],
        Rock::Alluvium => [150.0, 196.0, 104.0],
        Rock::Evaporite => [250.0, 250.0, 250.0],
        Rock::Tuff => [214.0, 196.0, 160.0],
    })
}

/// Blend between colour stops by `t` in 0..1.
fn ramp(stops: &[[f64; 3]], t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0) * (stops.len() - 1) as f64;
    let k = (t as usize).min(stops.len() - 2);
    let f = t - k as f64;
    [0, 1, 2].map(|c| stops[k][c] * (1.0 - f) + stops[k + 1][c] * f)
}

/// Rain in a year: 0 mm sand to 1,200 mm deep green-blue.
pub fn rain(l: &Land) -> Vec<u8> {
    let stops = [
        [222.0, 196.0, 140.0],
        [196.0, 200.0, 120.0],
        [110.0, 170.0, 90.0],
        [50.0, 130.0, 110.0],
        [40.0, 90.0, 140.0],
    ];
    paint(l, |i| ramp(&stops, l.climate.rain[i] as f64 / 1_200.0))
}

/// Yearly mean temperature: 0 °C blue-white to 26 °C deep orange.
pub fn heat(l: &Land) -> Vec<u8> {
    let stops = [
        [200.0, 220.0, 240.0],
        [140.0, 190.0, 150.0],
        [230.0, 210.0, 120.0],
        [220.0, 120.0, 60.0],
    ];
    paint(l, |i| ramp(&stops, l.climate.temp[i] as f64 / 260.0))
}

/// Snow lying today: bare ground in grey-brown, snow from thin grey-white to full white at
/// 50 mm of water and more.
pub fn snow(l: &Land, snow: &[u16]) -> Vec<u8> {
    paint(l, |i| {
        let t = (snow[i] as f64 / 50.0).min(1.0);
        if snow[i] == 0 {
            [150.0, 138.0, 120.0]
        } else {
            [200.0 + 50.0 * t, 205.0 + 45.0 * t, 215.0 + 40.0 * t]
        }
    })
}

/// Water: pale ground, streams blue (lighter where they stop in the dry months, wider with more
/// flow), ponds deep blue, salt flats white, marsh olive, springs red, shallow water table
/// greener.
pub fn water(l: &Land) -> Vec<u8> {
    let w = &l.water;
    paint(l, |i| {
        if w.is(i, kind::SPRING) {
            [220.0, 60.0, 50.0]
        } else if w.is(i, kind::POND) {
            [40.0, 90.0, 170.0]
        } else if w.is(i, kind::SALT) {
            [245.0, 242.0, 232.0]
        } else if w.is(i, kind::STREAM) {
            let f = (w.mean_flow(i) as f64 / 40.0).min(1.0);
            if w.is(i, kind::SEASONAL) {
                [120.0, 170.0, 210.0]
            } else {
                [70.0 - 30.0 * f, 130.0 - 30.0 * f, 210.0]
            }
        } else if w.is(i, kind::MARSH) {
            [120.0, 140.0, 80.0]
        } else {
            let t = (w.table[i] as f64 / 1_500.0).min(1.0);
            [170.0 + 50.0 * t, 190.0 + 25.0 * t, 150.0 + 45.0 * t]
        }
    })
}

/// Water in one month: standing and running water blue (deeper darker), turning jade where it
/// is salty soda water and red past 80 g/L; stream beds with no water this month sand; the
/// floor a pond left bare this month mud; salt crust white; everything else the relief.
pub fn water_month(l: &Land, m: usize) -> Vec<u8> {
    let w = &l.water;
    let n = l.size();
    let mut img = Vec::with_capacity(n * n * 3);
    for y in 0..n {
        for x in 0..n {
            let i = l.index(x, y);
            let lvl = w.level[i][m] as f64;
            let salt = w.salt_g_l(i, m);
            let c = if l.is_sea(i) {
                SEA
            } else if lvl > 0.0 {
                let d = (lvl / 150.0).min(1.0);
                let fresh = [90.0 - 50.0 * d, 160.0 - 70.0 * d, 220.0 - 40.0 * d];
                let jade = [110.0 - 50.0 * d, 170.0 - 60.0 * d, 120.0 - 40.0 * d];
                let red = [210.0 - 40.0 * d, 110.0 - 50.0 * d, 100.0 - 40.0 * d];
                let t = ((salt - 3.0) / 37.0).clamp(0.0, 1.0);
                let r = ((salt - 80.0) / 170.0).clamp(0.0, 1.0);
                [0, 1, 2].map(|k| (fresh[k] * (1.0 - t) + jade[k] * t) * (1.0 - r) + red[k] * r)
            } else if w.is(i, kind::SALT) {
                [245.0, 242.0, 232.0]
            } else if w.is(i, kind::POND) {
                [150.0, 132.0, 110.0]
            } else if w.is(i, kind::STREAM) {
                [228.0, 206.0, 150.0]
            } else {
                let s = shade(l, x, y);
                [178.0 * s, 168.0 * s, 140.0 * s]
            };
            img.extend(c.map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
    }
    png(n, n, &img)
}

/// Soil fertility: bare rock grey, poor sand to rich dark loam, peat brown, salt white; things
/// worth digging up as dots (flint black, clay orange, copper green, obsidian purple, tin blue).
pub fn soil(l: &Land) -> Vec<u8> {
    let s = &l.soil;
    let stops = [
        [226.0, 214.0, 170.0],
        [176.0, 170.0, 100.0],
        [104.0, 128.0, 60.0],
        [64.0, 84.0, 40.0],
    ];
    paint(l, |i| {
        let dep = l.deposits[i];
        if dep & deposit::FLINT != 0 {
            [30.0, 30.0, 34.0]
        } else if dep & deposit::COPPER != 0 {
            [40.0, 200.0, 150.0]
        } else if dep & deposit::OBSIDIAN != 0 {
            [120.0, 50.0, 160.0]
        } else if dep & deposit::TIN != 0 {
            [60.0, 90.0, 230.0]
        } else if dep & deposit::CLAY != 0 {
            [220.0, 110.0, 50.0]
        } else if s.salt[i] >= 150 {
            [250.0, 250.0, 246.0]
        } else if s.depth[i] == 0 {
            [150.0, 148.0, 146.0]
        } else if s.is_peat(i) {
            [96.0, 66.0, 40.0]
        } else {
            ramp(&stops, s.fertility[i] as f64 / 200.0)
        }
    })
}

/// Soil kinds: red earth rust, black clay near black, river silt grey-brown, salt white, soda
/// grey-white, calcrete chalk, loam tan, thin soil grey, peat dark brown; open water blue.
pub fn soil_kinds(l: &Land) -> Vec<u8> {
    paint(l, |i| {
        let w = &l.water;
        if w.is(i, kind::POND) || (w.is(i, kind::STREAM) && w.depth[i] > 5) {
            return [70.0, 120.0, 190.0];
        }
        match l.soil.kind[i] {
            SoilKind::Thin => [150.0, 148.0, 146.0],
            SoilKind::Loam => [196.0, 170.0, 122.0],
            SoilKind::Peat => [96.0, 66.0, 40.0],
            SoilKind::RedEarth => [186.0, 82.0, 48.0],
            SoilKind::BlackClay => [52.0, 46.0, 44.0],
            SoilKind::RiverSilt => [132.0, 120.0, 96.0],
            SoilKind::SaltCrust => [252.0, 252.0, 248.0],
            SoilKind::SodaCrust => [214.0, 214.0, 200.0],
            SoilKind::Calcrete => [238.0, 226.0, 190.0],
            SoilKind::Sand => [222.0, 204.0, 158.0],
        }
    })
}

/// Plants from above: bare ground pale, grass green (gold when dry), reeds teal, scrub olive,
/// oak dark green, willow silver-green, open water blue, burnt ground charcoal.
pub fn plants(l: &Land, p: &Plants, burn: Option<&[u8]>) -> Vec<u8> {
    let n = l.size();
    png(n, n, &plants_pixels(l, p, burn))
}

/// The plants picture as RGB pixels, one per cell.
pub fn plants_pixels(l: &Land, p: &Plants, burn: Option<&[u8]>) -> Vec<u8> {
    let full = FULL as f64;
    let mix = |a: [f64; 3], b: [f64; 3], t: f64| {
        let t = t.clamp(0.0, 1.0);
        [0, 1, 2].map(|c| a[c] * (1.0 - t) + b[c] * t)
    };
    pixels(l, |i| {
        let w = &l.water;
        if w.is(i, kind::POND) || (w.is(i, kind::STREAM) && w.depth[i] > 5) {
            return [60.0, 110.0, 190.0];
        }
        let mut c = if l.soil.depth[i] == 0 {
            [168.0, 164.0, 158.0]
        } else {
            [204.0, 186.0, 150.0]
        };
        // Curing grasses gold or green by how dry they stand; wet-ground plants blue-green;
        // bushes olive; trees dark, fever trees yellow-green.
        let share = |keep: &dyn Fn(Kind) -> bool| {
            ALL.iter()
                .filter(|k| keep(**k))
                .map(|&k| p.get(k, i) as f64)
                .sum::<f64>()
                / full
        };
        let grass = share(&|k| k.traits().cures);
        let wet = share(&|k| k.traits().layer == Layer::Ground && !k.traits().cures);
        let dry = p.dry[i] as f64 / 255.0;
        let green = mix([112.0, 166.0, 72.0], [214.0, 184.0, 104.0], dry);
        c = mix(c, green, grass.min(1.0));
        c = mix(c, [72.0, 150.0, 120.0], wet.min(1.0));
        c = mix(
            c,
            [110.0, 118.0, 56.0],
            share(&|k| k.traits().layer == Layer::Shrub).min(1.0) * 0.9,
        );
        // Heather purple-brown over the bushes it grows among.
        let heather = p.get(Kind::Heather, i) as f64 / full;
        c = mix(c, [128.0, 88.0, 110.0], heather.min(1.0) * 0.8);
        // Trees each in their own colour, mixed by their share of the canopy: fever trees
        // yellow-green, birch pale green, oak mid green, pine dark olive, spruce near black
        // blue-green, the rest dark green.
        let own = |k: Kind| -> [f64; 3] {
            match k {
                Kind::FeverTree => [176.0, 190.0, 70.0],
                Kind::Birch => [150.0, 196.0, 96.0],
                Kind::Oak => [78.0, 120.0, 50.0],
                Kind::ScotsPine => [86.0, 92.0, 40.0],
                Kind::NorwaySpruce => [26.0, 58.0, 48.0],
                _ => [60.0, 92.0, 44.0],
            }
        };
        let trees: Vec<(f64, [f64; 3])> = ALL
            .iter()
            .filter(|k| k.traits().layer == Layer::Canopy)
            .map(|&k| (p.get(k, i) as f64 / full, own(k)))
            .filter(|(v, _)| *v > 0.0)
            .collect();
        let total: f64 = trees.iter().map(|(v, _)| v).sum();
        if total > 0.0 {
            let tone = trees.iter().fold([0.0; 3], |a, (v, col)| {
                [0, 1, 2].map(|j| a[j] + col[j] * v / total)
            });
            c = mix(c, tone, total.min(1.0) * 0.95);
        }
        if let Some(b) = burn {
            let b = b[i];
            if b == 255 {
                return [240.0, 90.0, 30.0];
            }
            if b > 0 {
                c = mix(c, [50.0, 44.0, 40.0], 1.0 - b as f64 / 240.0);
            }
        }
        c
    })
}
