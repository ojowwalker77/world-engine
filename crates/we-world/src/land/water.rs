//! Water on and under the land: what the rain leaves after evaporation, how it splits between
//! running off and soaking in, the streams it gathers into month by month, the groundwater that
//! comes back up as springs where it meets rock it cannot pass, ponds in hollows, and marsh
//! where the ground stays wet.
//!
//! Worked out once from the rock, relief and climate. Same rule as the rest of the land:
//! `+ - * / sqrt` only, fixed order, integers stored.

use super::Land;
use super::grid::{Drainage, Grid, drain};
use super::rock::Rock;
use we_core::hash::StateHasher;

/// What water a cell holds. Bit flags.
pub mod kind {
    /// A stream runs here.
    pub const STREAM: u8 = 1 << 0;
    /// The water stops in the dry months: a stream that runs dry to its bed, a pond that
    /// shrinks back off part of its floor.
    pub const SEASONAL: u8 = 1 << 1;
    /// Standing water in a hollow.
    pub const POND: u8 = 1 << 2;
    /// Water with no way out: a salt lake, or the salt flat around it.
    pub const SALT: u8 = 1 << 3;
    /// Groundwater comes up here.
    pub const SPRING: u8 = 1 << 4;
    /// Waterlogged ground: reeds, sedge, peat.
    pub const MARSH: u8 = 1 << 5;
    /// The salt is soda: the lake's water came off volcanic rock, rich in bicarbonate, and
    /// turned alkaline as it dried.
    pub const SODA: u8 = 1 << 6;
}

/// Share of the groundwater coming from beyond the map that one fresh crack brings up.
const CRACK_SHARE: f64 = 0.02;

/// Seconds in an average month.
const MONTH_S: f64 = 30.4375 * 86_400.0;

/// The water of the land, per cell.
#[derive(Clone, Debug, Default)]
pub struct Water {
    /// Mean flow through the cell in each month, litres per second.
    pub flow: Vec<[u32; 12]>,
    /// Groundwater coming up at the cell, millilitres per second, year-round.
    pub spring: Vec<u32>,
    /// Depth of standing water in the month it stands deepest, cm.
    pub depth: Vec<u16>,
    /// How high water stands over the cell's ground in each month, cm: a pond's standing depth,
    /// or, in a stream or pond, the flow depth (about 30 cm x flow in m3/s ^ 0.4, Leopold and Maddock's
    /// at-a-station rule, from 2 L/s up), whichever is more. Views draw the water's surface at
    /// ground + this, so still water lies level and ground above it stands out as islands.
    pub level: Vec<[u16; 12]>,
    /// Salt in the water over the cell each month, tenths of a gram per litre (sea water is
    /// about 350, river water 1 or 2). 0 where no water stands or runs that month.
    pub salinity: Vec<[u16; 12]>,
    /// Depth down to the water table, cm (0 where the ground is wet at the surface).
    pub table: Vec<u16>,
    /// Height above the nearest stream downhill, cm: how high a flood must rise to reach it.
    pub rise: Vec<u16>,
    /// [`kind`] flags.
    pub kind: Vec<u8>,
}

impl Water {
    pub fn is(&self, i: usize, k: u8) -> bool {
        self.kind[i] & k != 0
    }

    /// Mean flow over the year, litres per second.
    /// Salt in the water over cell `i` in month `m`, g/L.
    pub fn salt_g_l(&self, i: usize, m: usize) -> f64 {
        self.salinity[i][m % 12] as f64 / 10.0
    }

    pub fn mean_flow(&self, i: usize) -> u32 {
        self.flow[i].iter().sum::<u32>() / 12
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for i in 0..self.kind.len() {
            for f in self.flow[i] {
                h.u32(f);
            }
            h.u32(self.spring[i]);
            h.write(&self.depth[i].to_le_bytes());
            for l in self.level[i] {
                h.write(&l.to_le_bytes());
            }
            for s in self.salinity[i] {
                h.write(&s.to_le_bytes());
            }
            h.write(&self.table[i].to_le_bytes());
            h.write(&self.rise[i].to_le_bytes());
            h.write(&[self.kind[i]]);
        }
    }
}

/// Share of a month's rain that evaporation and plants take back (Turc-Pike: actual
/// evaporation is `P / sqrt(1 + (P / PET)^2)`, so it never exceeds either rain or demand).
fn evaporated(p: f64, pet: f64) -> f64 {
    if p <= 0.0 {
        return 0.0;
    }
    if pet <= 0.0 {
        return 0.0;
    }
    let r = p / pet;
    p / (1.0 + r * r).sqrt()
}

/// Potential evaporation for each month, mm: the year's total shared out by warmth.
fn month_pet(land: &Land, i: usize) -> [f64; 12] {
    let c = &land.climate;
    let mut w = [0.0; 12];
    let mut sum = 0.0;
    for (m, v) in w.iter_mut().enumerate() {
        *v = (c.month_temp(i, m).max(0) as f64) / 10.0 + 3.0;
        sum += *v;
    }
    let pet = c.pet[i] as f64;
    w.map(|v| pet * v / sum)
}

/// How easily water soaks into the surface: the rock's, or the alluvium's where sediment is
/// deep enough to matter.
fn soak(land: &Land, i: usize) -> f64 {
    let rock = land.rock[i].permeability();
    let cover = (land.sediment[i] as f64 / 100.0).min(1.0);
    rock + (Rock::Alluvium.permeability() - rock) * cover
}

/// Height above the nearest stream cell downhill, metres, and which cell that is.
fn above_stream(d: &Drainage, h: &[f64], stream: &[bool]) -> (Vec<f64>, Vec<usize>) {
    let mut near = vec![0usize; h.len()];
    for &i in &d.order {
        let r = d.to[i];
        near[i] = if stream[i] || r == i { i } else { near[r] };
    }
    let above = (0..h.len()).map(|i| (h[i] - h[near[i]]).max(0.0)).collect();
    (above, near)
}

/// Years the lakes and their salt are run month by month before the year that is kept, so
/// each has settled into its rhythm of filling and drying from wherever it started.
const SETTLE_YEARS: usize = 30;

/// Salt water can hold before the rest comes out as crust, g/L (halite saturates near 360;
/// soda brines crust out somewhat sooner).
const SATURATED_G_L: f64 = 300.0;

/// Water counts as saline from here, g/L (lake scientists' line between fresh and salt).
const SALINE_G_L: f64 = 3.0;

/// Share of a month a linear store keeps, for a recession constant of `days` (an implicit
/// step, so the store never goes below zero).
fn keeps(days: f64) -> f64 {
    let k = days / 30.4375;
    k / (k + 1.0)
}

/// What a linear groundwater store gives out each month once it has settled into the year's
/// rhythm, for `recharge` coming in each month. The year's total out equals the total in;
/// only the timing changes: a quick store follows the rain, a slow one evens it out.
fn released(recharge: &[f64; 12], days: f64) -> [f64; 12] {
    let a = keeps(days);
    let mut store = 0.0;
    let mut out = [0.0; 12];
    for _year in 0..12 {
        for (m, o) in out.iter_mut().enumerate() {
            store += recharge[m];
            *o = store * (1.0 - a);
            store -= *o;
        }
    }
    out
}

/// A hollow the drainage had to fill, where water can stand.
struct Hollow {
    /// Its cells, lowest bed first.
    cells: Vec<usize>,
    /// Where water leaves it when full.
    spill: usize,
    /// Surface height when full, m.
    brim: f64,
    /// Water held, m3.
    volume: f64,
    /// Volume when full, m3.
    full: f64,
    /// Last whole year: salt that came in, g, and water that left with salt in it (over the
    /// brim and down through the bed), m3.
    salt_in: f64,
    left: f64,
    /// The year being run: the same sums.
    salt_in_now: f64,
    left_now: f64,
    /// Share of the salt coming in that came off soda-giving rock.
    soda: f64,
    /// The kept year, per month: volume, surface height, cells under water, water that left.
    month_volume: [f64; 12],
    month_level: [f64; 12],
    month_wet: [usize; 12],
    month_left: [f64; 12],
}

impl Hollow {
    /// Surface height and number of cells under water when it holds `v` m3 (cells of `area` m2
    /// each, bed heights `h`).
    fn surface(&self, v: f64, h: &[f64], area: f64) -> (f64, usize) {
        if v <= 0.0 {
            return (h[self.cells[0]], 0);
        }
        let mut held = 0.0;
        for j in 0..self.cells.len() {
            let bed = h[self.cells[j]];
            let next = if j + 1 < self.cells.len() {
                h[self.cells[j + 1]].min(self.brim)
            } else {
                self.brim
            };
            let wide = (j + 1) as f64 * area;
            let step = (next - bed).max(0.0) * wide;
            if held + step >= v || j + 1 == self.cells.len() {
                return ((bed + (v - held) / wide).min(self.brim), j + 1);
            }
            held += step;
        }
        (self.brim, self.cells.len())
    }
}

/// Work out the water of `land` (rock, relief and climate must be done).
pub fn water(land: &Land) -> Water {
    let g = Grid { n: land.size };
    let cell = land.config.cell_m as f64;
    let area = cell * cell;
    let litres_per_mm = area; // 1 mm over a cell, in litres
    let h: Vec<f64> = (0..g.len()).map(|i| land.height_m(i)).collect();
    let d = drain(g, &h, &land.outlets());
    let pets: Vec<[f64; 12]> = (0..g.len()).map(|i| month_pet(land, i)).collect();

    // 1. What each cell sheds each month, and what soaks down to groundwater each month.
    let mut quick = vec![[0.0f64; 12]; g.len()];
    let mut recharge = vec![[0.0f64; 12]; g.len()];
    for i in 0..g.len() {
        if land.is_sea(i) {
            continue;
        }
        let f = soak(land, i);
        for m in 0..12 {
            let p = land.climate.month_rain(i, m) as f64;
            let surplus = p - evaporated(p, pets[i][m]);
            quick[i][m] = surplus * (1.0 - f) * litres_per_mm / MONTH_S;
            recharge[i][m] = surplus * f * litres_per_mm / MONTH_S;
        }
    }
    // Salt each litre carries off a cell's rock, mg/L, and whether that rock gives soda.
    let solutes = |i: usize| land.rock[i].solutes_mg_l();
    let soda_rock = |i: usize| land.rock[i].gives_soda();

    // Groundwater drains out of the rock it soaked into slowly, at that rock's pace, so a
    // stream fed from below keeps running weeks or months after the rain stops.
    let mut ground: Vec<[f64; 12]> = (0..g.len())
        .map(|i| released(&recharge[i], land.rock[i].recession_days()))
        .collect();

    // The brook from upstream: the land above the map gets the inlet cell's rain, many times
    // over, and is made of the same rocks as the map, in the same shares. Its runoff comes in
    // month by month and its groundwater, drained at the pace of those rocks, as the brook's
    // base flow.
    let land_cells: Vec<usize> = (0..g.len()).filter(|&i| !land.is_sea(i)).collect();
    let share = 1.0 / land_cells.len().max(1) as f64;
    let upland_days: f64 = land_cells
        .iter()
        .map(|&i| land.rock[i].recession_days() * share)
        .sum();
    let upland_solutes: f64 = land_cells
        .iter()
        .map(|&i| land.rock[i].solutes_mg_l() * share)
        .sum();
    let upland_soda: f64 = land_cells
        .iter()
        .filter(|&&i| land.rock[i].gives_soda())
        .map(|&i| land.rock[i].solutes_mg_l() * share)
        .sum();
    let catch = land.catchment();
    let mut emerge = vec![[0.0f64; 12]; g.len()];
    let mut emerge_salt = vec![[0.0f64; 2]; g.len()];
    for i in 0..g.len() {
        if catch[i] > 1.0 {
            let k = catch[i] - 1.0;
            let base = released(&recharge[i], upland_days);
            for m in 0..12 {
                quick[i][m] *= 1.0 + k;
                emerge[i][m] += base[m] * k;
            }
            let mean = base.iter().sum::<f64>() / 12.0 * k;
            emerge_salt[i] = [mean * upland_solutes, mean * upland_soda];
        }
    }

    // Groundwater from beyond the map comes down the valley's floor. Fresh cracks a quake
    // opened tap it: each takes a share and brings it up as a spring, at most half of it all
    // between them; the rest still reaches the brook where it comes in. A crack's water keeps
    // the upland's rhythm and salt.
    let cracks: Vec<usize> = (0..g.len())
        .filter(|&i| land.has(i, super::flag::CRACKED) && !land.is_sea(i))
        .collect();
    let mut cracked = vec![0.0f64; g.len()];
    if !cracks.is_empty() {
        let regional: f64 = emerge.iter().map(|e| e.iter().sum::<f64>() / 12.0).sum();
        let tapped = (regional * CRACK_SHARE * cracks.len() as f64).min(regional * 0.5);
        if regional > 0.0 {
            let frac = tapped / regional;
            let each = frac / cracks.len() as f64;
            let mut month = [0.0f64; 12];
            for e in emerge.iter_mut() {
                for m in 0..12 {
                    month[m] += e[m];
                    e[m] *= 1.0 - frac;
                }
            }
            for s in emerge_salt.iter_mut() {
                s[0] *= 1.0 - frac;
                s[1] *= 1.0 - frac;
            }
            for &c in &cracks {
                for m in 0..12 {
                    emerge[c][m] += month[m] * each;
                }
                let mean = regional * each;
                emerge_salt[c][0] += mean * upland_solutes;
                emerge_salt[c][1] += mean * upland_soda;
                cracked[c] += mean;
            }
        }
    }

    // 2. Groundwater follows the slope through rock that lets it pass. Where it runs into
    //    rock that does not (or a fault), it comes up as a spring. Where it reaches a stream it
    //    feeds it from below. Upstream first. It keeps the salt of the rock it soaked into.
    let channel_start = (40_000.0 / area).max(8.0);
    let drained = d.accumulate(&catch);
    let channel: Vec<bool> = (0..g.len()).map(|i| drained[i] >= channel_start).collect();
    let fault = |i: usize| land.has(i, super::flag::FAULT);
    let mut ground_salt: Vec<[f64; 2]> = (0..g.len())
        .map(|i| {
            let mean = ground[i].iter().sum::<f64>() / 12.0;
            let salt = mean * solutes(i);
            [salt, if soda_rock(i) { salt } else { 0.0 }]
        })
        .collect();
    let mut spring = cracked;
    for &i in d.order.iter().rev() {
        let r = d.to[i];
        let carried = ground[i];
        let salt = ground_salt[i];
        let to = if r == i {
            Some(i)
        } else {
            let blocked = land.rock[i].aquifer() && !land.rock[r].aquifer();
            if blocked || (fault(r) && !fault(i)) {
                spring[r] += carried.iter().sum::<f64>() / 12.0;
                Some(r)
            } else if channel[r] {
                Some(r)
            } else {
                None
            }
        };
        match to {
            Some(t) => {
                for m in 0..12 {
                    emerge[t][m] += carried[m];
                }
                emerge_salt[t][0] += salt[0];
                emerge_salt[t][1] += salt[1];
            }
            None => {
                for m in 0..12 {
                    ground[r][m] += carried[m];
                }
                ground_salt[r][0] += salt[0];
                ground_salt[r][1] += salt[1];
            }
        }
    }
    // Concentration of what comes up at each cell, mg/L, and its soda share.
    let emerge_conc: Vec<[f64; 2]> = (0..g.len())
        .map(|i| {
            let mean = emerge[i].iter().sum::<f64>() / 12.0;
            if mean > 0.0 {
                [emerge_salt[i][0] / mean, emerge_salt[i][1] / mean]
            } else {
                [0.0, 0.0]
            }
        })
        .collect();

    // 3. Everything that runs off or comes up, gathered downstream, as a yearly mean first:
    //    the hollows' spill points are where most of it gathers.
    let local: Vec<f64> = (0..g.len())
        .map(|i| (quick[i].iter().sum::<f64>() + emerge[i].iter().sum::<f64>()) / 12.0)
        .collect();
    let annual = d.accumulate(&local);

    // 4. Hollows the drainage had to fill.
    let lake: Vec<f64> = (0..g.len()).map(|i| d.filled[i] - h[i]).collect();
    let mut hollows: Vec<Hollow> = Vec::new();
    let mut hollow_of = vec![usize::MAX; g.len()];
    let mut spill_of = vec![usize::MAX; g.len()];
    for start in 0..g.len() {
        if hollow_of[start] != usize::MAX || lake[start] < 0.2 || land.is_sea(start) {
            continue;
        }
        let id = hollows.len();
        let mut cells = vec![start];
        hollow_of[start] = id;
        let mut k = 0;
        while k < cells.len() {
            let i = cells[k];
            k += 1;
            for (j, _) in g.around(i) {
                if hollow_of[j] == usize::MAX && lake[j] >= 0.2 && !land.is_sea(j) {
                    hollow_of[j] = id;
                    cells.push(j);
                }
            }
        }
        let spill = cells
            .iter()
            .copied()
            .max_by(|&a, &b| annual[a].total_cmp(&annual[b]).then(b.cmp(&a)))
            .unwrap_or(start);
        cells.sort_by(|&a, &b| h[a].total_cmp(&h[b]).then(a.cmp(&b)));
        let brim = cells
            .iter()
            .map(|&i| d.filled[i])
            .fold(f64::INFINITY, f64::min);
        let full: f64 = cells.iter().map(|&i| (brim - h[i]).max(0.0) * area).sum();
        spill_of[spill] = id;
        hollows.push(Hollow {
            cells,
            spill,
            brim,
            volume: full,
            full,
            salt_in: 0.0,
            left: 0.0,
            salt_in_now: 0.0,
            left_now: 0.0,
            soda: 0.0,
            month_volume: [0.0; 12],
            month_level: [0.0; 12],
            month_wet: [0; 12],
            month_left: [0.0; 12],
        });
    }

    // 5. Month by month, upstream first: streams gather what the land sheds and what comes up
    //    from below. In dry country (rain under 0.65 of what the air could take) the water
    //    table lies below the stream bed, so a stream loses water down into its own bed and up
    //    into the air as it goes, and a small one runs dry partway down (a sand river). A hollow
    //    takes what reaches it; its water rises and falls as inflow, rain on it, evaporation
    //    off it and seepage through its silted floor come and go, and it spills over the brim
    //    only when full. Run for some years first so each hollow has settled.
    let losing: Vec<bool> = (0..g.len())
        .map(|i| land.climate.aridity(i) < 650 && channel[i] && hollow_of[i] == usize::MAX)
        .collect();
    let mut flow = vec![[0u32; 12]; g.len()];
    let mut salt_flow = vec![[0.0f64; 12]; g.len()];
    let mut mean = vec![0.0f64; g.len()];
    let mut q = vec![0.0f64; g.len()];
    let mut load = vec![[0.0f64; 2]; g.len()];
    for year in 0..=SETTLE_YEARS {
        let kept = year == SETTLE_YEARS;
        for m in 0..12 {
            for i in 0..g.len() {
                let quick_salt = quick[i][m] * solutes(i);
                q[i] = quick[i][m] + emerge[i][m];
                let up = emerge[i][m];
                let c = emerge_conc[i];
                load[i] = [
                    quick_salt + up * c[0],
                    if soda_rock(i) { quick_salt } else { 0.0 } + up * c[1],
                ];
            }
            for &i in d.order.iter().rev() {
                let mut out = q[i].max(0.0);
                let mut salt = load[i];
                let hid = spill_of[i];
                if hid != usize::MAX {
                    let hl = &mut hollows[hid];
                    let pet = pets[hl.spill][m];
                    let rain = land.climate.month_rain(hl.spill, m) as f64;
                    let in_m3 = out * MONTH_S / 1000.0;
                    hl.volume += in_m3;
                    let (_, wet) = hl.surface(hl.volume, &h, area);
                    let surface = wet as f64 * area;
                    // Open water loses what the air can take; the floor, sealed with silt and
                    // clay, lets a tenth of a millimetre a day through on alluvium, less on
                    // tight rock (lake clays pass about 1e-9 m/s).
                    let evap = (pet - rain) / 1000.0 * surface;
                    let seep = soak(land, hl.cells[0]) * 0.0003 * 30.4375 * surface;
                    let seep = seep.min((hl.volume - evap).max(0.0));
                    hl.volume = (hl.volume - evap - seep).max(0.0);
                    let over = (hl.volume - hl.full).max(0.0);
                    hl.volume -= over;
                    out = over * 1000.0 / MONTH_S;
                    hl.salt_in_now += salt[0] * MONTH_S / 1000.0;
                    hl.soda += salt[1] * MONTH_S / 1000.0;
                    hl.left_now += over + seep;
                    // At steady state what leaves carries out as much salt as came in over
                    // the year; share it out by the water that leaves this month.
                    let share = if hl.left > 0.0 { over / hl.left } else { 0.0 };
                    let carried = hl.salt_in * share * 1000.0 / MONTH_S;
                    let soda_share = if salt[0] > 0.0 {
                        (salt[1] / salt[0]).min(1.0)
                    } else {
                        0.0
                    };
                    salt = [carried, carried * soda_share];
                    if kept {
                        let (lv, wet) = hl.surface(hl.volume, &h, area);
                        hl.month_volume[m] = hl.volume;
                        hl.month_level[m] = lv;
                        hl.month_wet[m] = wet;
                        hl.month_left[m] = over + seep;
                    }
                    if m == 11 {
                        hl.salt_in = hl.salt_in_now;
                        hl.left = hl.left_now;
                        hl.salt_in_now = 0.0;
                        hl.left_now = 0.0;
                        if !kept {
                            hl.soda = 0.0;
                        }
                    }
                } else if losing[i] && out > 0.0 {
                    // Wetted bed about 4.9 sqrt(Q) m wide (Wolman's downstream rule): about
                    // a metre at 50 L/s. A sandy bed takes about half a metre of water a day.
                    let wide = 4.9 * (out / 1000.0).sqrt();
                    let bed = wide * cell;
                    let sink = soak(land, i) * 1.5 / 86_400.0 * bed * 1000.0;
                    let air = pets[i][m] / 1000.0 / MONTH_S * bed * 1000.0;
                    let lost = (sink + air).min(out);
                    let sunk = sink.min(lost);
                    let keep = if out > 0.0 { 1.0 - sunk / out } else { 0.0 };
                    salt = [salt[0] * keep, salt[1] * keep];
                    out -= lost;
                }
                if kept {
                    flow[i][m] = out.round() as u32;
                    salt_flow[i][m] = if out > 0.0 { salt[0] / out } else { 0.0 };
                    mean[i] += out / 12.0;
                }
                let r = d.to[i];
                if r != i {
                    q[r] += out;
                    load[r][0] += salt[0];
                    load[r][1] += salt[1];
                }
            }
        }
    }

    // 6. What the hollows hold through the kept year, and how salty it is. Salt comes in with
    //    the water and leaves only with water that spills or seeps; evaporation leaves it
    //    behind. Settled, the salt held makes what leaves carry out as much as came in, so a
    //    lake that overflows stays fresh and one that only evaporates turns to brine, then
    //    crust.
    let mut kind = vec![0u8; g.len()];
    let mut depth = vec![0u16; g.len()];
    let mut pond = vec![[0u16; 12]; g.len()];
    let mut salinity = vec![[0u16; 12]; g.len()];
    for hl in &hollows {
        let rate: f64 = (0..12)
            .filter(|&m| hl.month_volume[m] > 0.0)
            .map(|m| hl.month_left[m] / hl.month_volume[m])
            .sum();
        let held = if rate > 0.0 {
            hl.salt_in / rate
        } else {
            f64::INFINITY
        };
        let conc: [f64; 12] = std::array::from_fn(|m| {
            let v = hl.month_volume[m];
            if v > 0.0 && hl.salt_in > 0.0 {
                // g per m3 is mg per litre; g/L is that / 1000.
                (held / v / 1000.0).min(SATURATED_G_L)
            } else {
                0.0
            }
        });
        let wet_months: Vec<usize> = (0..12).filter(|&m| hl.month_wet[m] > 0).collect();
        let mean_conc = if wet_months.is_empty() {
            0.0
        } else {
            wet_months.iter().map(|&m| conc[m]).sum::<f64>() / wet_months.len() as f64
        };
        let saline = mean_conc >= SALINE_G_L || (rate == 0.0 && hl.salt_in > 0.0);
        let soda = hl.salt_in > 0.0 && hl.soda / hl.salt_in > 0.5;
        let top = hl
            .month_level
            .iter()
            .zip(hl.month_wet.iter())
            .filter(|&(_, &w)| w > 0)
            .map(|(&l, _)| l)
            .fold(f64::NEG_INFINITY, f64::max);
        let most = hl.month_wet.iter().copied().max().unwrap_or(0);
        let least = hl.month_wet.iter().copied().min().unwrap_or(0);
        for (n, &i) in hl.cells.iter().enumerate() {
            for m in 0..12 {
                let dep = hl.month_level[m] - h[i];
                if n < hl.month_wet[m] && dep >= 0.05 {
                    pond[i][m] = (dep * 100.0).round().min(u16::MAX as f64) as u16;
                    salinity[i][m] = (conc[m] * 10.0).round().min(u16::MAX as f64) as u16;
                }
            }
            let deepest = pond[i].iter().copied().max().unwrap_or(0);
            if n < most && deepest >= 20 {
                kind[i] |= kind::POND;
                depth[i] = deepest;
                if n >= least || pond[i].contains(&0) {
                    kind[i] |= kind::SEASONAL;
                }
            }
            // A salt lake, the bed it leaves as it shrinks and the flat its high water reaches.
            if saline && (n < most || h[i] < top + 0.5) {
                kind[i] |= kind::SALT;
                if soda {
                    kind[i] |= kind::SODA;
                }
            }
        }
    }

    // Streams, where flow gathers into a channel.
    for i in 0..g.len() {
        if land.is_sea(i) {
            continue;
        }
        // Across the flat floor of a filled hollow water spreads in sheets, not a channel.
        if channel[i] && mean[i] >= 1.0 && lake[i] < 0.05 && kind[i] & kind::POND == 0 {
            kind[i] |= kind::STREAM;
            let low = flow[i].iter().copied().min().unwrap_or(0) as f64;
            if low < 0.1 * mean[i] || low < 0.5 {
                kind[i] |= kind::SEASONAL;
            }
            for m in 0..12 {
                if flow[i][m] > 0 {
                    salinity[i][m] = (salt_flow[i][m] / 100.0).round().min(u16::MAX as f64) as u16;
                }
            }
        }
        if spring[i] >= 0.05 {
            kind[i] |= kind::SPRING;
        }
    }

    // 7. The water table, and marsh where it sits at the surface on flat ground.
    let recharge: Vec<f64> = recharge
        .iter()
        .map(|r| r.iter().sum::<f64>() / 12.0)
        .collect();
    let ground: Vec<f64> = ground
        .iter()
        .map(|r| r.iter().sum::<f64>() / 12.0)
        .collect();
    let stream: Vec<bool> = (0..g.len()).map(|i| kind[i] & kind::STREAM != 0).collect();
    let (above, _) = above_stream(&d, &h, &stream);
    let mut table = vec![0u16; g.len()];
    for i in 0..g.len() {
        if land.is_sea(i) || kind[i] & (kind::STREAM | kind::POND | kind::SPRING) != 0 {
            continue;
        }
        // Water tables follow the ground but flatter: deep under ridges, shallow by streams,
        // deeper in rock that drains quickly.
        let soak_depth = 0.3 + soak(land, i);
        let wet_from_below = (ground[i] + recharge[i] * 4.0) / (cell * 0.002);
        let m = (above[i] * soak_depth - wet_from_below).max(0.0);
        table[i] = (m * 100.0).round().min(u16::MAX as f64) as u16;
    }
    for i in 0..g.len() {
        if land.is_sea(i) || kind[i] & (kind::STREAM | kind::POND) != 0 {
            continue;
        }
        let near_spring =
            kind[i] & kind::SPRING != 0 || g.around(i).any(|(j, _)| kind[j] & kind::SPRING != 0);
        let flat = land.slope(i) < 0.03;
        let dry = land.climate.aridity(i) < 350;
        if flat && !dry && (table[i] < 30 || (near_spring && table[i] < 100)) {
            kind[i] |= kind::MARSH;
            table[i] = 0;
        }
    }

    let level = (0..g.len())
        .map(|i| {
            std::array::from_fn(|m| {
                let stream = if kind[i] & kind::STREAM != 0 {
                    crate::cell::stream_depth_cm(flow[i][m])
                } else {
                    0.0
                };
                (stream.round() as u16).max(pond[i][m])
            })
        })
        .collect();
    Water {
        flow,
        level,
        salinity,
        spring: spring
            .iter()
            .map(|&s| (s * 1000.0).round() as u32)
            .collect(),
        depth,
        table,
        rise: above
            .iter()
            .map(|&a| (a * 100.0).round().min(u16::MAX as f64) as u16)
            .collect(),
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::{LandConfig, flag};
    use we_core::prelude::Rng;

    fn valley() -> Land {
        let cfg = LandConfig {
            size: 64,
            erosion_steps: 60,
            ..LandConfig::default()
        };
        Land::generate(cfg, &mut Rng::from_seed(5))
    }

    #[test]
    fn water_stands_in_streams_and_ponds_only() {
        let land = valley();
        let w = &land.water;
        let mut streams = 0;
        for i in 0..w.kind.len() {
            for m in 0..12 {
                if w.level[i][m] > 0 {
                    assert!(
                        w.is(i, kind::STREAM | kind::POND),
                        "water standing on dry ground at {i}"
                    );
                }
            }
            let top = w.level[i].iter().copied().max().unwrap_or(0);
            assert!(
                top >= w.depth[i],
                "a pond stands its full depth in its wettest month"
            );
            if w.is(i, kind::STREAM) && w.level[i].iter().any(|&l| l > 0) {
                streams += 1;
            }
        }
        assert!(streams > 0, "streams carry water");
    }

    fn rift(upstream_ha: u32, seed: u64) -> Land {
        let cfg = LandConfig {
            upstream_ha,
            ..LandConfig::rift_floor()
        };
        Land::generate(cfg, &mut Rng::from_seed(seed))
    }

    #[test]
    fn a_store_gives_back_what_it_took_only_later() {
        let mut rain = [0.0; 12];
        rain[3] = 120.0;
        rain[9] = 120.0;
        for days in [15.0, 45.0, 150.0] {
            let out = released(&rain, days);
            let total: f64 = out.iter().sum();
            assert!((total - 240.0).abs() < 1e-6, "{days}: {total}");
            assert!(out[1] < out[4], "drains away in the dry months");
        }
        // A slow store keeps more running at the end of the dry season.
        assert!(released(&rain, 150.0)[2] > released(&rain, 15.0)[2]);
    }

    #[test]
    fn a_rift_lake_with_no_river_rises_in_the_rains_and_turns_to_soda() {
        let land = rift(0, 2);
        let w = &land.water;
        let wet = |m: usize| {
            (0..w.kind.len())
                .filter(|&i| w.is(i, kind::POND) && w.level[i][m] > 0)
                .count()
        };
        // Long rains (April-May) against the end of the long dry (February).
        assert!(wet(4) > 4 * wet(1).max(1), "may {} feb {}", wet(4), wet(1));
        // With no way out, its salt stays: a soda lake and the crust around it.
        let salty = (0..w.kind.len())
            .filter(|&i| w.is(i, kind::SALT | kind::SODA))
            .count();
        assert!(salty > 100, "{salty}");
        let brine = (0..w.kind.len())
            .flat_map(|i| w.salinity[i])
            .max()
            .unwrap_or(0);
        assert!(
            brine >= 300,
            "salt as it dries: {} g/L",
            brine as f64 / 10.0
        );
    }

    #[test]
    fn a_small_rift_river_runs_in_the_rains_and_dries_to_its_bed() {
        let land = rift(300, 3);
        let w = &land.water;
        let inlet = (0..land.flags.len())
            .find(|&i| land.has(i, flag::INLET))
            .unwrap();
        let f = w.flow[inlet];
        assert!(
            f[4] > 10 && f[9] > 10,
            "runs in the long and short rains: {f:?}"
        );
        assert!(f[1] <= 1 && f[2] <= 1, "dry by February-March: {f:?}");
        let dry_beds = (0..w.kind.len())
            .filter(|&i| w.is(i, kind::STREAM) && w.level[i][1] == 0 && w.level[i][4] > 0)
            .count();
        assert!(dry_beds > 0, "some stretch is a bed of sand in the dry");
    }

    #[test]
    fn a_lake_that_overflows_stays_fresh() {
        let land = rift(6000, 2);
        let w = &land.water;
        for i in 0..w.kind.len() {
            if w.is(i, kind::POND) {
                assert!(
                    !w.is(i, kind::SALT),
                    "the big river keeps the floor lake fresh"
                );
            }
        }
    }

    #[test]
    fn evaporation_never_exceeds_rain_or_demand() {
        for (p, pet) in [(10.0, 200.0), (200.0, 10.0), (80.0, 80.0), (0.0, 50.0)] {
            let e = evaporated(p, pet);
            assert!(e <= p + 1e-9 && e <= pet + 1e-9, "{p} {pet} {e}");
        }
    }

    #[test]
    fn the_valley_stream_leaves_by_the_outlet() {
        let land = valley();
        let w = &land.water;
        let out: u32 = (0..land.flags.len())
            .filter(|&i| land.has(i, flag::OUTLET))
            .map(|i| w.mean_flow(i))
            .sum();
        assert!(out > 0, "no water leaves the valley");
        assert!(
            (0..land.flags.len()).any(|i| land.has(i, flag::OUTLET) && w.is(i, kind::STREAM)),
            "no stream reaches the outlet"
        );
    }

    #[test]
    fn flow_only_grows_downstream_apart_from_rounding() {
        let land = valley();
        let g = Grid { n: land.size };
        let h: Vec<f64> = (0..g.len()).map(|i| land.height_m(i)).collect();
        let d = drain(g, &h, &land.outlets());
        for i in 0..g.len() {
            let r = d.to[i];
            if r != i {
                for m in 0..12 {
                    assert!(land.water.flow[r][m] + 1 >= land.water.flow[i][m]);
                }
            }
        }
    }
}
