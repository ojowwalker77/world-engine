//! The things that stand up on the soft view's ground, drawn in code once into one atlas: trees
//! and bushes by kind and season, rocks, reeds. Each is drawn lit from the upper left, with a
//! darker rim so it reads against the ground, and its foot at the bottom middle.

use we_world::life::plants::Kind;

use super::paint::{Canvas, Rgba, alpha, hash, mix, rgb, shade};

/// Atlas pixels per metre of a sprite's drawn size.
pub const PPM: f32 = 26.0;

/// What a sprite shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Look {
    Spruce,
    Pine,
    Birch,
    Broadleaf,
    Willow,
    Bush,
    Heather,
    Rock,
    Reeds,
}

impl Look {
    /// How a plant kind is drawn, if it stands up at all.
    pub fn of(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::NorwaySpruce => Look::Spruce,
            Kind::ScotsPine => Look::Pine,
            Kind::Birch => Look::Birch,
            Kind::Willow => Look::Willow,
            Kind::Heather => Look::Heather,
            Kind::Bilberry | Kind::Shrub => Look::Bush,
            Kind::Reed => Look::Reeds,
            Kind::Grass
            | Kind::Moss
            | Kind::BogSedge
            | Kind::PeatMoss
            | Kind::RedOatGrass
            | Kind::StarGrass
            | Kind::GuineaGrass
            | Kind::WireGrass
            | Kind::SaltGrass
            | Kind::Sedge => return None,
            _ => Look::Broadleaf,
        })
    }

    /// Width over height of the sprite.
    pub fn aspect(self) -> f32 {
        match self {
            Look::Spruce => 0.5,
            Look::Pine => 0.62,
            Look::Birch => 0.62,
            Look::Broadleaf => 0.9,
            Look::Willow => 1.0,
            Look::Bush => 1.5,
            Look::Heather => 1.7,
            Look::Rock => 1.5,
            Look::Reeds => 1.1,
        }
    }

    /// Height the sprite is drawn at in the atlas, metres (the view scales it).
    fn ref_h(self) -> f32 {
        match self {
            Look::Spruce | Look::Pine | Look::Birch | Look::Broadleaf => 9.0,
            Look::Willow => 6.0,
            Look::Bush | Look::Heather => 1.4,
            Look::Rock => 1.6,
            Look::Reeds => 1.8,
        }
    }
}

/// How a day's season and weather dress a sprite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dress {
    /// Share of leaves on, 0..1, for the trees that drop them.
    pub leaves: f32,
    /// Turning gold.
    pub turning: bool,
    /// Snow lying on it.
    pub snow: bool,
    /// Heather in flower.
    pub bloom: bool,
}

impl Default for Dress {
    fn default() -> Self {
        Self {
            leaves: 1.0,
            turning: false,
            snow: false,
            bloom: false,
        }
    }
}

/// Variants of each look, so a stand of one kind is not one tree repeated.
pub const VARIANTS: u32 = 4;

/// Where a sprite sits in the atlas.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// Atlas pixels: x, y, w, h.
    pub rect: [u32; 4],
}

/// What an atlas sprite is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    Plant(Look, u32),
    /// A person by id, doing something.
    Person(
        u32,
        crate::people_figures::Carry,
        crate::people_figures::Wrap,
        super::folk::Act,
    ),
    /// An animal: species, winter coat, antlers, gait.
    Beast(
        we_world::life::animals::Species,
        bool,
        bool,
        super::folk::Gait,
    ),
    Camp(super::folk::CampKey),
}

pub struct Atlas {
    pub w: u32,
    pub h: u32,
    /// Premultiplied RGBA.
    pub rgba: Vec<u8>,
    slots: std::collections::BTreeMap<Key, Slot>,
}

/// Every plant look and variant for one day's dress.
pub fn plants(dress: &std::collections::BTreeMap<Look, Dress>) -> Vec<(Key, Canvas)> {
    let looks = [
        Look::Spruce,
        Look::Pine,
        Look::Birch,
        Look::Broadleaf,
        Look::Willow,
        Look::Bush,
        Look::Heather,
        Look::Rock,
        Look::Reeds,
    ];
    let mut drawn = Vec::new();
    for look in looks {
        let d = dress.get(&look).copied().unwrap_or_default();
        for v in 0..VARIANTS {
            drawn.push((Key::Plant(look, v), draw(look, v, d)));
        }
    }
    drawn
}

impl Atlas {
    pub fn get(&self, key: Key) -> Option<Slot> {
        self.slots.get(&key).copied()
    }

    /// Pack drawn sprites into one atlas, tallest first, in shelves.
    pub fn build(mut drawn: Vec<(Key, Canvas)>) -> Self {
        drawn.sort_by(|a, b| b.1.h.cmp(&a.1.h).then(a.0.cmp(&b.0)));
        let w = 4096usize;
        let (mut x, mut y, mut row) = (0usize, 0usize, 0usize);
        let mut places = Vec::new();
        for (_, c) in &drawn {
            if x + c.w + 2 > w {
                x = 0;
                y += row + 2;
                row = 0;
            }
            places.push((x, y));
            x += c.w + 2;
            row = row.max(c.h);
        }
        let h = (y + row).next_power_of_two().max(64);
        let mut atlas = Canvas::new(w, h);
        let mut slots = std::collections::BTreeMap::new();
        for ((key, c), (x, y)) in drawn.iter().zip(places) {
            atlas.blit(c, x, y);
            slots.insert(
                *key,
                Slot {
                    rect: [x as u32, y as u32, c.w as u32, c.h as u32],
                },
            );
        }
        Self {
            w: w as u32,
            h: h as u32,
            rgba: atlas.bytes(),
            slots,
        }
    }
}

/// A canvas for one sprite of `look`.
fn canvas(look: Look) -> (Canvas, f32, f32) {
    let h = look.ref_h() * PPM;
    let w = h * look.aspect();
    (Canvas::new(w.ceil() as usize, h.ceil() as usize), w, h)
}

/// Light from the upper left: 1.25 on the lit side of a blob to 0.8 on the far side.
fn lit(c: Rgba, cx: f32, cy: f32, r: f32, x: f32, y: f32) -> Rgba {
    let t = (((x - cx) + (y - cy) * 1.2) / (r * 2.2)).clamp(-1.0, 1.0);
    shade(c, 1.02 - 0.24 * t)
}

/// A crown of round clumps read as one mass: one dark rim round the whole of it, the clumps
/// lit from the upper left across the crown, deeper ones darker, light flecks on the lit side.
fn crown(c: &mut Canvas, blobs: &[(f32, f32, f32, f32)], body: Rgba, seed: u64, snow: bool) {
    if blobs.is_empty() {
        return;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y, rx, ry) in blobs {
        x0 = x0.min(x - rx);
        y0 = y0.min(y - ry);
        x1 = x1.max(x + rx);
        y1 = y1.max(y + ry);
    }
    let (cx, cy, r) = (
        (x0 + x1) / 2.0,
        (y0 + y1) / 2.0,
        ((x1 - x0).max(y1 - y0)) / 2.0,
    );
    let rim = r * 0.035 + 0.8;
    for &(x, y, rx, ry) in blobs {
        c.ellipse(x, y + rim * 0.5, rx + rim, ry + rim, shade(body, 0.42));
    }
    // Back clumps first (higher up and to the right are further from the light).
    let mut order: Vec<usize> = (0..blobs.len()).collect();
    order.sort_by(|&a, &b| {
        let k = |i: usize| blobs[i].1 - (blobs[i].0 - cx) * 0.3;
        k(a).total_cmp(&k(b))
    });
    for (n, &i) in order.iter().enumerate() {
        let (x, y, rx, ry) = blobs[i];
        let vary = 0.94 + 0.1 * hash(seed * 77 + i as u64);
        // Each clump is lit on its own upper left too, so the crown reads as many leaves.
        c.ellipse_with(x, y, rx, ry, |px, py| {
            let whole = lit(body, cx, cy, r, px, py);
            let own = ((px - x) + (py - y) * 1.1) / (rx + ry);
            shade(whole, vary * (1.04 - 0.22 * own.clamp(-1.0, 1.0)))
        });
        let _ = n;
    }
    for k in 0..(blobs.len() as u64 * 2) {
        let (x, y, rx, ry) =
            blobs[(hash(seed * 31 + k) * blobs.len() as f32) as usize % blobs.len()];
        let a = 3.6 + hash(seed * 37 + k) * 1.6;
        let d = 0.25 + 0.4 * hash(seed * 41 + k);
        let (fx, fy) = (x + a.cos() * rx * d, y + a.sin() * ry * d);
        if fx < cx + r * 0.2 {
            c.ellipse(fx, fy, rx * 0.2, ry * 0.15, alpha(shade(body, 1.32), 0.55));
        }
    }
    if snow {
        for &(x, y, rx, ry) in blobs {
            snow_on(c, x, y, rx, ry);
        }
    }
}

fn snow_on(c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32) {
    c.ellipse(
        cx - rx * 0.1,
        cy - ry * 0.45,
        rx * 0.75,
        ry * 0.4,
        rgb(240, 243, 246),
    );
}

fn draw(look: Look, v: u32, d: Dress) -> Canvas {
    let seed = (look as u64) << 8 | v as u64;
    let r = |k: u64| hash(seed * 1013 + k);
    let (mut c, w, h) = canvas(look);
    match look {
        Look::Spruce => {
            let body = mix(rgb(38, 78, 58), rgb(46, 88, 62), r(1));
            let trunk = rgb(82, 56, 40);
            let mx = w / 2.0;
            c.taper([mx, h], [mx, h * 0.6], w * 0.09, w * 0.04, trunk);
            let tiers = 6 + (r(2) * 2.0) as usize;
            let top = h * 0.02;
            let foot = h * 0.88;
            // Tiers from the bottom up, each a drooping skirt narrower than the one below.
            for t in 0..tiers {
                let f = t as f32 / tiers as f32;
                let y0 = foot - (foot - top) * f;
                let y1 = foot - (foot - top) * (f + 1.6 / tiers as f32).min(1.0);
                let half = (w * 0.48) * (1.0 - f * 0.85) * (0.92 + 0.12 * r(10 + t as u64));
                let lean = (r(20 + t as u64) - 0.5) * w * 0.04;
                let skirt = |dx: f32, k: f32| {
                    vec![
                        [mx + lean * k, y1 - dx],
                        [mx + half + dx, y0 + dx * 0.4],
                        [mx + half * 0.55, y0 - h * 0.018],
                        [mx + half * 0.1, y0 + h * 0.012 + dx * 0.4],
                        [mx - half * 0.35, y0 - h * 0.015],
                        [mx - half - dx, y0 + dx * 0.4],
                    ]
                };
                c.poly(&skirt(w * 0.03, 1.0), shade(body, 0.5));
                let tier = skirt(0.0, 1.0);
                c.poly_with(&tier, |x, _| {
                    // Lit on the left, in the shade on the right.
                    if x < mx + lean {
                        shade(body, 1.18)
                    } else {
                        shade(body, 0.86)
                    }
                });
                if d.snow {
                    c.poly(
                        &[
                            [mx + lean, y1 + h * 0.01],
                            [mx + half * 0.6, y0 - h * 0.035],
                            [mx - half * 0.7, y0 - h * 0.03],
                        ],
                        alpha(rgb(240, 243, 246), 0.92),
                    );
                }
            }
        }
        Look::Pine => {
            let bark = rgb(150, 82, 52);
            let body = mix(rgb(70, 108, 64), rgb(84, 118, 66), r(1));
            let mx = w / 2.0 + (r(2) - 0.5) * w * 0.08;
            let crown_y = h * (0.3 + 0.08 * r(3));
            c.taper(
                [w / 2.0, h],
                [mx, crown_y],
                w * 0.1,
                w * 0.05,
                shade(bark, 0.6),
            );
            c.taper(
                [w / 2.0 - w * 0.01, h],
                [mx - w * 0.01, crown_y],
                w * 0.06,
                w * 0.03,
                bark,
            );
            // A branch or two out to side clumps.
            let n = 4 + (r(4) * 3.0) as u64;
            let mut blobs = Vec::new();
            for k in 0..n {
                let a = (k as f32 / n as f32) * std::f32::consts::PI + r(30 + k) * 0.5;
                let dx = a.cos() * w * 0.27;
                let dy = -a.sin() * h * 0.16 + h * 0.03;
                blobs.push((
                    mx + dx,
                    crown_y + dy,
                    w * (0.22 + 0.08 * r(40 + k)),
                    h * 0.09,
                ));
            }
            blobs.push((mx, crown_y - h * 0.14, w * 0.28, h * 0.11));
            blobs.push((mx + w * 0.05, crown_y - h * 0.24, w * 0.2, h * 0.08));
            for &(x, y, _, _) in &blobs {
                c.line(
                    [mx, crown_y + h * 0.05],
                    [x, y + h * 0.02],
                    w * 0.03,
                    shade(bark, 0.7),
                );
            }
            crown(&mut c, &blobs, body, seed, d.snow);
        }
        Look::Birch | Look::Broadleaf | Look::Willow => {
            let summer = match look {
                Look::Birch => mix(rgb(118, 150, 60), rgb(138, 162, 66), r(1)),
                Look::Willow => rgb(128, 156, 104),
                _ => rgb(92, 128, 52),
            };
            let gold = mix(rgb(222, 170, 52), rgb(236, 196, 70), r(1));
            let leaf = if d.turning { gold } else { summer };
            let bark = if look == Look::Birch {
                rgb(232, 228, 214)
            } else {
                rgb(96, 72, 52)
            };
            let mx = w / 2.0;
            let crown_y = h * if look == Look::Willow { 0.62 } else { 0.6 };
            let top = h * 0.05;
            c.taper(
                [mx, h],
                [mx + (r(2) - 0.5) * w * 0.1, crown_y],
                w * 0.11,
                w * 0.05,
                shade(bark, 0.55),
            );
            c.taper(
                [mx - w * 0.012, h],
                [mx + (r(2) - 0.5) * w * 0.1 - w * 0.01, crown_y],
                w * 0.07,
                w * 0.03,
                bark,
            );
            if look == Look::Birch {
                for k in 0..6 {
                    let y = h - (h - crown_y) * (0.1 + 0.15 * k as f32 + 0.05 * r(50 + k));
                    c.line(
                        [mx - w * 0.03, y],
                        [mx + w * 0.01, y + h * 0.004],
                        h * 0.008,
                        rgb(40, 36, 32),
                    );
                }
            }
            // Bare twigs show as the leaves go.
            let bare = 1.0 - d.leaves;
            if bare > 0.3 {
                for k in 0..7 {
                    let a = std::f32::consts::PI * (0.15 + 0.7 * r(60 + k));
                    let len = (h - crown_y) * 0.7 + h * 0.1 * r(70 + k);
                    let from = [mx, crown_y + h * 0.1];
                    let to = [mx + a.cos() * len * 0.8, crown_y - a.sin() * len * 0.9];
                    c.line(from, to, w * 0.02, shade(bark, 0.5));
                }
            }
            if d.leaves > 0.05 {
                let n = 9 + (r(5) * 5.0) as u64;
                let cy = (crown_y + top) / 2.0 + h * 0.02;
                let ry_all = (crown_y - top) * 0.5;
                let rx_all = w * 0.44;
                let sz = d.leaves.sqrt();
                let blobs: Vec<_> = (0..n)
                    .map(|k| {
                        let a = r(80 + k) * std::f32::consts::TAU;
                        let dd = 0.72 * r(90 + k).sqrt();
                        (
                            mx + a.cos() * rx_all * dd,
                            cy + a.sin() * ry_all * dd,
                            rx_all * (0.3 + 0.12 * r(100 + k)) * sz,
                            ry_all * (0.27 + 0.1 * r(110 + k)) * sz,
                        )
                    })
                    .collect();
                crown(&mut c, &blobs, leaf, seed, d.snow);
            }
        }
        Look::Bush | Look::Heather => {
            let body = if look == Look::Heather {
                mix(rgb(96, 88, 66), rgb(108, 96, 70), r(1))
            } else if d.turning {
                rgb(170, 78, 54)
            } else {
                mix(rgb(70, 112, 58), rgb(86, 124, 62), r(1))
            };
            let n = 3 + (r(2) * 3.0) as u64;
            let blobs: Vec<_> = (0..n)
                .map(|k| {
                    (
                        w * (0.27 + 0.46 * r(10 + k)),
                        h * (0.55 + 0.15 * r(20 + k)),
                        w * 0.2,
                        h * 0.33,
                    )
                })
                .collect();
            crown(&mut c, &blobs, body, seed, d.snow);
            if look == Look::Heather && d.bloom && !d.snow {
                // Purple flowers spattered over the top.
                for k in 0..40u64 {
                    let (x, y, rx, ry) = blobs[(k as usize) % blobs.len()];
                    let a = r(200 + k) * std::f32::consts::TAU;
                    let dd = r(300 + k).sqrt() * 0.85;
                    let (fx, fy) = (x + a.cos() * rx * dd, y + a.sin() * ry * dd - ry * 0.15);
                    let pink = mix(rgb(178, 98, 150), rgb(206, 130, 178), r(400 + k));
                    c.ellipse(fx, fy, w * 0.025, h * 0.035, pink);
                }
            }
        }
        Look::Rock => {
            let base = mix(rgb(150, 142, 134), rgb(172, 160, 148), r(1));
            let n = 7;
            let pts: Vec<[f32; 2]> = (0..n)
                .map(|k| {
                    let a = std::f32::consts::PI * (k as f32 / (n - 1) as f32);
                    let rr = 0.85 + 0.3 * r(10 + k as u64);
                    [
                        w / 2.0 - a.cos() * w * 0.46 * rr,
                        h * 0.95 - a.sin() * h * 0.8 * rr,
                    ]
                })
                .collect();
            let mut rim = pts.clone();
            rim.iter_mut().for_each(|p| {
                p[0] = w / 2.0 + (p[0] - w / 2.0) * 1.06;
                p[1] -= h * 0.03;
            });
            c.poly(&rim, shade(base, 0.5));
            c.poly_with(&pts, |x, y| {
                let t = ((x - w * 0.4) / w + (y - h * 0.4) / h).clamp(-1.0, 1.0);
                shade(base, 1.08 - 0.3 * t)
            });
            // Lichen.
            for k in 0..3 {
                c.ellipse(
                    w * (0.3 + 0.4 * r(30 + k)),
                    h * (0.4 + 0.35 * r(40 + k)),
                    w * 0.07,
                    h * 0.05,
                    alpha(rgb(176, 170, 96), 0.7),
                );
            }
            if d.snow {
                c.ellipse(w * 0.47, h * 0.3, w * 0.36, h * 0.14, rgb(240, 243, 246));
            }
        }
        Look::Reeds => {
            let green = if d.turning || d.leaves < 0.5 {
                rgb(190, 164, 100)
            } else {
                rgb(118, 146, 72)
            };
            for k in 0..14 {
                let x0 = w * (0.2 + 0.6 * r(10 + k));
                let lean = (r(20 + k) - 0.5) * w * 0.5;
                let tall = h * (0.55 + 0.45 * r(30 + k));
                c.line(
                    [x0, h],
                    [x0 + lean, h - tall],
                    w * 0.035,
                    shade(green, 0.8 + 0.4 * r(40 + k)),
                );
                if r(50 + k) > 0.6 {
                    c.ellipse(
                        x0 + lean,
                        h - tall + h * 0.04,
                        w * 0.035,
                        h * 0.06,
                        rgb(110, 80, 56),
                    );
                }
            }
        }
    }
    c
}
