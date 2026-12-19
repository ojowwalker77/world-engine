//! Things nobody wrote: patterns that real savannas show and that no rule in this code writes
//! directly. Each has a detector, measured on the same run as the balance report. A pattern
//! earns a tick only when its detector fires and nothing in the code produces it outright.
//!
//! The patterns come in two groups:
//! - **Now**: the land and plant loops can make them today (fire, grass, bushes, soil, and where
//!   the animals happen to eat).
//! - **Waits for brains**: they are about animals choosing where to be. Every animal still
//!   moves by stand-in group rules until the trained brains replace them, so these are
//!   measured and shown but never ticked yet.
//!
//! A pattern that a rule writes directly is marked "written in" and is never ticked, whatever
//! its detector says: the rule is named, so anyone can check.

use std::fmt::Write as _;

use we_world::land::Land;
use we_world::life::animals::{self, AnimalEvent, Animals, Doing};
use we_world::life::plants::{FULL, Layer, Mouth, Plants};
use we_world::weather::Weather;

/// Which group a pattern is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// The land and plant loops can make it today.
    Now,
    /// Needs animals that choose for themselves.
    Brains,
}

/// Where a pattern stands on this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Its detector fired and no rule writes it.
    Emerged,
    /// Its detector did not fire.
    NotYet,
    /// Too little happened on this run to tell (no fires, no kills).
    CantTell,
    /// A rule in the code produces it directly: never ticked.
    Written,
    /// About animals choosing; waits for the trained brains.
    WaitsForBrains,
}

impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Status::Emerged => "emerged",
            Status::NotYet => "not_yet",
            Status::CantTell => "cant_tell",
            Status::Written => "written_in",
            Status::WaitsForBrains => "waits_for_brains",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Status::Emerged => "emerged",
            Status::NotYet => "not yet",
            Status::CantTell => "can't tell",
            Status::Written => "written in",
            Status::WaitsForBrains => "waits for brains",
        }
    }
}

/// One pattern and what this run showed of it.
#[derive(Clone, Debug)]
pub struct Finding {
    pub key: &'static str,
    pub name: &'static str,
    pub group: Group,
    /// What the real pattern is, in plain words.
    pub what: &'static str,
    /// The field work it comes from.
    pub source: &'static str,
    /// What the detector asks for.
    pub test: &'static str,
    /// What this run measured.
    pub measured: String,
    /// Whether the detector fired; `None` when too little happened to tell.
    pub fired: Option<bool>,
    /// The rule that writes the pattern directly, if any.
    pub written_by: Option<&'static str>,
}

impl Finding {
    pub fn status(&self) -> Status {
        if self.written_by.is_some() {
            Status::Written
        } else if self.group == Group::Brains {
            Status::WaitsForBrains
        } else {
            match self.fired {
                Some(true) => Status::Emerged,
                Some(false) => Status::NotYet,
                None => Status::CantTell,
            }
        }
    }
}

/// Plant-eaters' grass eating per hour and cell; fire by cell and year; kills by place. Fed
/// hour by hour while the report runs.
pub struct Watch {
    n: usize,
    cell_m: f64,
    cells: Vec<usize>,
    /// Land cells (not sea, not standing water): where grass and fire can be.
    ground: Vec<usize>,
    rainfed: Vec<usize>,
    /// Grass the plant-eaters on each cell wanted, kg, whole run and this year.
    graze: Vec<f64>,
    graze_year: Vec<f64>,
    /// Years each cell burned in, and the last one (u32::MAX never).
    burned_years: Vec<u16>,
    last_burn: Vec<u32>,
    burned_this_year: Vec<bool>,
    /// Separate fire scars, summed over the years.
    scars: u32,
    year: u32,
    /// Woody and canopy cover at the start, 0..1.
    woody_start: Vec<f64>,
    canopy_start: Vec<f64>,
    /// Distance to water fit to drink, by month, m.
    to_water: Vec<Vec<f64>>,
    /// Kills by hunters of the land: (cell, month).
    kills: Vec<(usize, usize)>,
    /// The year's hot grazing cells, for how many stay hot the next year.
    hot_last: Vec<usize>,
    lawn_years: Vec<(f64, f64, Option<f64>)>,
    /// Grass at dry month ends by distance to water: sums and counts per band.
    pio_grass: [f64; 3],
    pio_n: [f64; 3],
    pio_graze: [f64; 3],
    pio_cells: [f64; 3],
    rain_year: Vec<f64>,
    fire_year: Vec<f64>,
    rain_now: f64,
    fire_now: f64,
    on_mound: Vec<usize>,
    around_mound: Vec<usize>,
}

/// Distance bands from water for the bare rings, m.
const BANDS: [f64; 2] = [40.0, 120.0];
/// Within this of water, a kill is at the water, m.
const AT_WATER_M: f64 = 40.0;

fn woody(p: &Plants, i: usize) -> f64 {
    let tree = p.layer(Layer::Canopy, i) as f64 / FULL as f64;
    let bush = p.layer(Layer::Shrub, i) as f64 / FULL as f64;
    1.0 - (1.0 - tree) * (1.0 - bush)
}

/// Straight-line-ish distance (8 neighbours, chamfer) from every cell to the nearest `source`.
fn distance(n: usize, cell_m: f64, source: impl Fn(usize) -> bool) -> Vec<f64> {
    let big = f64::MAX / 4.0;
    let mut d: Vec<f64> = (0..n * n)
        .map(|i| if source(i) { 0.0 } else { big })
        .collect();
    let (a, b) = (cell_m, cell_m * std::f64::consts::SQRT_2);
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let mut v = d[i];
            if x > 0 {
                v = v.min(d[i - 1] + a);
            }
            if y > 0 {
                v = v.min(d[i - n] + a);
                if x > 0 {
                    v = v.min(d[i - n - 1] + b);
                }
                if x + 1 < n {
                    v = v.min(d[i - n + 1] + b);
                }
            }
            d[i] = v;
        }
    }
    for y in (0..n).rev() {
        for x in (0..n).rev() {
            let i = y * n + x;
            let mut v = d[i];
            if x + 1 < n {
                v = v.min(d[i + 1] + a);
            }
            if y + 1 < n {
                v = v.min(d[i + n] + a);
                if x + 1 < n {
                    v = v.min(d[i + n + 1] + b);
                }
                if x > 0 {
                    v = v.min(d[i + n - 1] + b);
                }
            }
            d[i] = v;
        }
    }
    d
}

fn band(d: f64) -> usize {
    BANDS.iter().filter(|&&b| d >= b).count()
}

fn mean_of(v: &[f64], cells: &[usize]) -> f64 {
    cells.iter().map(|&i| v[i]).sum::<f64>() / cells.len().max(1) as f64
}

/// Pearson correlation.
fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len()) as f64;
    if n < 2.0 {
        return 0.0;
    }
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        sab += (x - ma) * (y - mb);
        saa += (x - ma) * (x - ma);
        sbb += (y - mb) * (y - mb);
    }
    if saa == 0.0 || sbb == 0.0 {
        0.0
    } else {
        sab / (saa * sbb).sqrt()
    }
}

/// The cells of `of` sorted by `by`, lowest first.
fn ranked(of: &[usize], by: &[f64]) -> Vec<usize> {
    let mut v = of.to_vec();
    v.sort_by(|&a, &b| by[a].total_cmp(&by[b]).then(a.cmp(&b)));
    v
}

/// Separate patches (4 neighbours) among the cells marked.
fn patches(n: usize, mark: &[bool]) -> u32 {
    let mut seen = vec![false; mark.len()];
    let mut count = 0;
    let mut stack = Vec::new();
    for s in 0..mark.len() {
        if !mark[s] || seen[s] {
            continue;
        }
        count += 1;
        seen[s] = true;
        stack.push(s);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % n, i / n);
            let mut push = |j: usize| {
                if mark[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < n {
                push(i + 1);
            }
            if y > 0 {
                push(i - n);
            }
            if y + 1 < n {
                push(i + n);
            }
        }
    }
    count
}

impl Watch {
    pub fn new(
        land: &Land,
        p: &Plants,
        cells: &[usize],
        rainfed: &[usize],
        on_mound: &[usize],
        around_mound: &[usize],
    ) -> Self {
        let n = land.size();
        let cell_m = land.config.cell_m as f64;
        let ground: Vec<usize> = cells
            .iter()
            .copied()
            .filter(|&i| land.water.kind[i] == 0)
            .collect();
        let to_water = (0..12)
            .map(|m| distance(n, cell_m, |i| animals::drinkable(land, i, m)))
            .collect();
        let mut woody_start = vec![0.0; n * n];
        let mut canopy_start = vec![0.0; n * n];
        for &i in cells {
            woody_start[i] = woody(p, i);
            canopy_start[i] = p.layer(Layer::Canopy, i) as f64 / FULL as f64;
        }
        Self {
            n,
            cell_m,
            cells: cells.to_vec(),
            ground,
            rainfed: rainfed.to_vec(),
            graze: vec![0.0; n * n],
            graze_year: vec![0.0; n * n],
            burned_years: vec![0; n * n],
            last_burn: vec![u32::MAX; n * n],
            burned_this_year: vec![false; n * n],
            scars: 0,
            year: 0,
            woody_start,
            canopy_start,
            to_water,
            kills: Vec::new(),
            hot_last: Vec::new(),
            lawn_years: Vec::new(),
            pio_grass: [0.0; 3],
            pio_n: [0.0; 3],
            pio_graze: [0.0; 3],
            pio_cells: [0.0; 3],
            rain_year: Vec::new(),
            fire_year: Vec::new(),
            rain_now: 0.0,
            fire_now: 0.0,
            on_mound: on_mound.to_vec(),
            around_mound: around_mound.to_vec(),
        }
    }

    /// After every hour: the grass each feeding plant-eater wants, where it stands.
    pub fn hour(&mut self, a: &Animals) {
        let side = self.n as f32 * self.cell_m as f32;
        for an in &a.list {
            let t = an.traits();
            let plants = t.plant_share();
            if plants <= 0.0 || a.doing_of(an) != Doing::Feeding {
                continue;
            }
            let grass = plants * (1.0 - 0.5 * (t.browse.0 + t.browse.1));
            if grass <= 0.0 || an.x < 0.0 || an.y < 0.0 || an.x >= side || an.y >= side {
                continue;
            }
            let i = (an.y as f64 / self.cell_m) as usize * self.n
                + (an.x as f64 / self.cell_m) as usize;
            let kg = an.daily_kg() * grass / 24.0;
            self.graze[i] += kg;
            self.graze_year[i] += kg;
        }
    }

    /// After every day.
    pub fn day(&mut self, w: &Weather, a: &Animals, month: usize) {
        self.rain_now += w.rain as f64 / 10.0;
        for &i in &self.cells {
            if w.burn[i] == 1 {
                self.burned_this_year[i] = true;
                self.fire_now += 1.0;
            }
        }
        for e in &a.events {
            if let AnimalEvent::Hunted {
                hunter,
                killed: true,
                cell,
                ..
            } = e
                && !hunter.traits().aquatic
            {
                self.kills.push((*cell as usize, month));
            }
        }
    }

    /// At each month's end.
    pub fn month(&mut self, p: &Plants, month: usize, dry: bool) {
        if !dry {
            return;
        }
        let d = &self.to_water[month];
        for &i in &self.rainfed {
            let b = band(d[i]);
            self.pio_grass[b] += p.food(i, Mouth::Graze, 0.0).kg_m2;
            self.pio_n[b] += 1.0;
        }
    }

    /// At each year's end.
    pub fn year(&mut self, p: &Plants) {
        let mut scar = vec![false; self.n * self.n];
        for &i in &self.cells {
            if self.burned_this_year[i] {
                self.burned_years[i] += 1;
                self.last_burn[i] = self.year;
                scar[i] = true;
            }
        }
        self.scars += patches(self.n, &scar);
        self.burned_this_year.iter_mut().for_each(|b| *b = false);

        // Grazing lawns: the tenth of grassland grazed hardest this year, against the rest of
        // the grassland that was grazed at all.
        let grazed: Vec<usize> = self
            .ground
            .iter()
            .copied()
            .filter(|&i| self.graze_year[i] > 0.0 && p.layer(Layer::Ground, i) > 0)
            .collect();
        if grazed.len() >= 50 {
            let r = ranked(&grazed, &self.graze_year);
            let cut = r.len() * 9 / 10;
            let (rest, hot) = r.split_at(cut);
            let height =
                |c: &[usize]| c.iter().map(|&i| p.ground_m(i)).sum::<f64>() / c.len() as f64;
            let protein = |c: &[usize]| {
                let (mut kg, mut pr) = (0.0, 0.0);
                for &i in c {
                    let f = p.food(i, Mouth::Graze, 0.0);
                    kg += f.kg_m2;
                    pr += f.kg_m2 * f.protein;
                }
                pr / kg.max(1e-9)
            };
            let h = height(hot) / height(rest).max(1e-9);
            let pr = protein(hot) / protein(rest).max(1e-9);
            let stay = if self.hot_last.is_empty() {
                None
            } else {
                let mut last = self.hot_last.clone();
                last.sort_unstable();
                let kept = hot.iter().filter(|i| last.binary_search(i).is_ok()).count();
                Some(kept as f64 / hot.len() as f64)
            };
            self.lawn_years.push((h, pr, stay));
            self.hot_last = hot.to_vec();
        }
        self.graze_year.iter_mut().for_each(|g| *g = 0.0);

        self.rain_year.push(self.rain_now);
        self.fire_year.push(self.fire_now);
        self.rain_now = 0.0;
        self.fire_now = 0.0;
        self.year += 1;
    }

    /// What the run showed, pattern by pattern.
    pub fn findings(&mut self, p: &Plants) -> Vec<Finding> {
        let years = self.year.max(1);
        let cell_ha = self.cell_m * self.cell_m / 10_000.0;
        for &i in &self.rainfed {
            let d = self.to_water.iter().map(|w| w[i]).fold(0.0, f64::max);
            let b = band(d);
            self.pio_graze[b] += self.graze[i];
            self.pio_cells[b] += 1.0;
        }
        let mut out = Vec::new();

        // 1. Fire mosaic.
        {
            let land = self.ground.len().max(1) as f64;
            let never = self
                .ground
                .iter()
                .filter(|&&i| self.last_burn[i] == u32::MAX)
                .count() as f64
                / land;
            let recent = self
                .ground
                .iter()
                .filter(|&&i| self.last_burn[i] != u32::MAX && self.year - self.last_burn[i] <= 3)
                .count() as f64
                / land;
            let older = 1.0 - never - recent;
            let enough = self.scars > 0;
            out.push(Finding {
                key: "fire_mosaic",
                name: "Fire leaves a patchwork",
                group: Group::Now,
                what: "Fires burn some ground and miss the rest, so the land is a quilt of fresh scars, older burns and ground that has not burned in a long time.",
                source: "Parr & Andersen 2006 (Conserv Biol 20:1610); Laris 2002 (Hum Ecol 30:155)",
                test: "three fire ages (burned in the last 3 years, burned earlier, never burned) each on 5% of the land or more, from 5 or more separate scars",
                measured: format!(
                    "{:.0}% burned in the last 3 years, {:.0}% earlier, {:.0}% never; {} separate scars",
                    recent * 100.0,
                    older * 100.0,
                    never * 100.0,
                    self.scars
                ),
                fired: enough.then_some(
                    recent >= 0.05 && older >= 0.05 && never >= 0.05 && self.scars >= 5,
                ),
                written_by: None,
            });
        }

        // 2. Wet years feed the next year's fires.
        {
            let pairs = self.rain_year.len().saturating_sub(1);
            let r = if pairs >= 2 {
                pearson(&self.rain_year[..pairs], &self.fire_year[1..])
            } else {
                0.0
            };
            let burned: f64 = self.fire_year.iter().sum();
            out.push(Finding {
                key: "wet_years_fuel_fire",
                name: "Wet years feed next year's fires",
                group: Group::Now,
                what: "A wet year grows tall grass; it cures in the dry season and the year after burns more.",
                source: "van Wilgen et al. 2004 (Conserv Biol 18:1533); Archibald et al. 2009 (Glob Change Biol 15:613)",
                test: "correlation of a year's rain with the next year's burned area of 0.4 or more, over 8 or more years",
                measured: format!(
                    "r = {r:.2} over {pairs} pairs of years, {:.1} ha burned in all",
                    burned * cell_ha
                ),
                fired: (pairs >= 8 && burned > 0.0).then_some(r >= 0.4),
                written_by: None,
            });
        }

        // Grassland grazed, in quarters by how hard.
        let grass: Vec<usize> = self
            .rainfed
            .iter()
            .copied()
            .filter(|&i| p.layer(Layer::Ground, i) > 0 || self.graze[i] > 0.0)
            .collect();
        let r = ranked(&grass, &self.graze);
        let q = r.len() / 4;
        let (light, heavy) = (&r[..q], &r[r.len() - q..]);
        let heavy_grazed = q > 0 && mean_of(&self.graze, heavy) > 0.0;

        // 3. Grazers make firebreaks.
        {
            let rate = |c: &[usize]| {
                c.iter().map(|&i| self.burned_years[i] as f64).sum::<f64>()
                    / (c.len().max(1) as f64 * years as f64)
            };
            let (h, l) = (rate(heavy), rate(light));
            out.push(Finding {
                key: "grazers_firebreaks",
                name: "Grazers make firebreaks",
                group: Group::Now,
                what: "Where animals keep the grass short there is little to burn, so fire skips the heavily grazed ground.",
                source: "Archibald et al. 2005 (Ecol Appl 15:96); Waldram et al. 2008 (Ecosystems 11:101)",
                test: "the hardest-grazed quarter of rain-fed grassland burns at most 0.7 times as often as the lightest-grazed quarter",
                measured: format!(
                    "hardest-grazed quarter burns {:.1}% of years, lightest {:.1}%",
                    h * 100.0,
                    l * 100.0
                ),
                fired: (heavy_grazed && l > 0.0).then_some(h <= 0.7 * l),
                written_by: None,
            });
        }

        // 4. Grazing lawns.
        {
            let tail = &self.lawn_years[self.lawn_years.len() / 2..];
            let n = tail.len().max(1) as f64;
            let h = tail.iter().map(|y| y.0).sum::<f64>() / n;
            let pr = tail.iter().map(|y| y.1).sum::<f64>() / n;
            let stays: Vec<f64> = tail.iter().filter_map(|y| y.2).collect();
            let stay = stays.iter().sum::<f64>() / stays.len().max(1) as f64;
            out.push(Finding {
                key: "grazing_lawns",
                name: "Grazing lawns",
                group: Group::Now,
                what: "Patches grazed again and again stay short, green and rich, and the animals keep coming back to them year after year.",
                source: "McNaughton 1984 (Am Nat 124:863); Hempson et al. 2015 (Science 350:1056)",
                test: "the hardest-grazed tenth of grassland (second half of the run) is 0.8 times as tall as the rest or less, 1.1 times as rich in protein or more, and 30% of it is the same ground as the year before",
                measured: format!(
                    "{h:.2} times as tall, {pr:.2} times the protein, {:.0}% the same ground as the year before",
                    stay * 100.0
                ),
                fired: (!tail.is_empty() && !stays.is_empty()).then_some(h <= 0.8 && pr >= 1.1 && stay >= 0.3),
                written_by: None,
            });
        }

        // 5. Bushes thicken under heavy grazing.
        {
            let change = |c: &[usize]| {
                c.iter()
                    .map(|&i| woody(p, i) - self.woody_start[i])
                    .sum::<f64>()
                    / c.len().max(1) as f64
                    * 100.0
            };
            let (h, l) = (change(heavy), change(light));
            out.push(Finding {
                key: "shrub_encroachment",
                name: "Bushes thicken under heavy grazing",
                group: Group::Now,
                what: "Hard grazing thins the grass: less competition for woody seedlings and less fuel to burn them back, so bushes close in.",
                source: "Roques, O'Connor & Watkinson 2001 (J Appl Ecol 38:268); van Auken 2009 (J Environ Manage 90:2931)",
                test: "woody cover on the hardest-grazed quarter of rain-fed ground gains 3 points or more over the lightest-grazed quarter during the run",
                measured: format!(
                    "woody cover {h:+.1} points on the hardest-grazed quarter, {l:+.1} on the lightest"
                ),
                fired: heavy_grazed.then_some(h - l >= 3.0),
                written_by: None,
            });
        }

        // 6. Trees come up in fire-free gaps.
        {
            let gained: Vec<usize> = self
                .ground
                .iter()
                .copied()
                .filter(|&i| {
                    p.layer(Layer::Canopy, i) as f64 / FULL as f64 - self.canopy_start[i] >= 0.1
                })
                .collect();
            let unburned = |c: &[usize]| {
                c.iter().filter(|&&i| self.last_burn[i] == u32::MAX).count() as f64
                    / c.len().max(1) as f64
            };
            let (g, all) = (unburned(&gained), unburned(&self.ground));
            out.push(Finding {
                key: "fire_free_recruitment",
                name: "Trees come up in fire-free gaps",
                group: Group::Now,
                what: "Young trees only grow out of the flames' reach where fire leaves them alone for some years.",
                source: "Higgins, Bond & Trollope 2000 (J Ecol 88:213)",
                test: "ground that gained a tenth of tree cover is 1.2 times as likely as the land as a whole to have never burned",
                measured: format!(
                    "{} cells gained trees; {:.0}% of them never burned, against {:.0}% of the land",
                    gained.len(),
                    g * 100.0,
                    all * 100.0
                ),
                fired: (!gained.is_empty() && all < 1.0).then_some(g >= 1.2 * all),
                written_by: Some(
                    "fire burns back any tree younger than its kind's fire_escape_years (plants.rs, Traits::fire_escape_years), so trees gaining where fire stays away follows from that one rule",
                ),
            });
        }

        // 7. Termite mounds as fertile islands.
        {
            let rich =
                |c: &[usize]| mean_of(&p.rich.iter().map(|&v| v as f64).collect::<Vec<_>>(), c);
            let (on, around) = (rich(&self.on_mound), rich(&self.around_mound));
            out.push(Finding {
                key: "mound_islands",
                name: "Termite mounds are fertile islands",
                group: Group::Now,
                what: "Termites carry nitrogen home, so the mounds grow greener, richer plants than the ground around.",
                source: "Pringle et al. 2010 (PLoS Biol 8:e1000377); Sileshi et al. 2010 (Agric Ecosyst Environ 135:16)",
                test: "1.3 times the given-back nitrogen on mounds as around them",
                measured: format!("{on:.2} g N/m² on mounds, {around:.2} around"),
                fired: (!self.on_mound.is_empty()).then_some(on >= 1.3 * around.max(1e-9)),
                written_by: Some(
                    "termites carry what they forage home to the mound's soil (fields.rs, termites_month)",
                ),
            });
        }

        // 8. Herds.
        out.push(Finding {
            key: "herds_form",
            name: "Herds form",
            group: Group::Brains,
            what: "Animals bunch together because each is safer near others, with no rule telling them to.",
            source: "Hamilton 1971 (J Theor Biol 31:295); Fryxell et al. 2007 (Nature 449:1041)",
            test: "none yet: needs animals that move on their own",
            measured: "every animal comes onto the land in a group and moves with it".into(),
            fired: None,
            written_by: Some(
                "the stand-in group rule: animals arrive and move as groups (animals/mod.rs, Group); no animal chooses to join",
            ),
        });

        // 9. Danger at the water.
        {
            let mut near_cells = 0usize;
            for &i in &self.ground {
                if self.to_water.iter().map(|w| w[i]).sum::<f64>() / 12.0 < AT_WATER_M {
                    near_cells += 1;
                }
            }
            let near_kills = self
                .kills
                .iter()
                .filter(|&&(i, m)| self.to_water[m][i] < AT_WATER_M)
                .count();
            let far_kills = self.kills.len() - near_kills;
            let far_cells = self.ground.len().saturating_sub(near_cells);
            let ratio = (near_kills as f64 / near_cells.max(1) as f64)
                / (far_kills as f64 / far_cells.max(1) as f64).max(1e-9);
            out.push(Finding {
                key: "water_danger",
                name: "Waterholes are dangerous",
                group: Group::Brains,
                what: "Prey must come to drink, so lions hunt where the water is and kills cluster there.",
                source: "Hopcraft, Sinclair & Packer 2005 (J Anim Ecol 74:559); Valeix et al. 2009 (Ecology 90:23)",
                test: "kills by land hunters per hectare within 40 m of water twice those elsewhere, from 5 kills or more",
                measured: if self.kills.len() >= 5 {
                    format!(
                        "{} kills ({near_kills} at the water); {ratio:.1} times the rate per hectare at the water",
                        self.kills.len()
                    )
                } else {
                    format!("{} kills by land hunters: too few to tell", self.kills.len())
                },
                fired: (self.kills.len() >= 5).then_some(ratio >= 2.0),
                written_by: None,
            });
        }

        // 10. Bare rings around water.
        {
            let g = |b: usize| self.pio_grass[b] / self.pio_n[b].max(1.0);
            let e = |b: usize| self.pio_graze[b] / self.pio_cells[b].max(1.0);
            let (gn, gf) = (g(0), g(2));
            let (en, ef) = (e(0), e(2));
            out.push(Finding {
                key: "piosphere",
                name: "Bare rings around water",
                group: Group::Brains,
                what: "Animals that must drink graze hardest near the water, leaving a ring of bare, trampled ground that thickens into grass farther out.",
                source: "Lange 1969 (J Range Manage 22:396); Andrew 1988 (Trends Ecol Evol 3:336)",
                test: "in dry months, grass within 40 m of water is 0.8 times that beyond 120 m or less, and grazing 1.5 times as hard",
                measured: format!(
                    "grass {gn:.3} kg/m² near water, {gf:.3} far; grazing {:.1} times as hard near",
                    en / ef.max(1e-9)
                ),
                fired: (self.pio_n[0] > 0.0 && self.pio_n[2] > 0.0)
                    .then_some(gn <= 0.8 * gf && en >= 1.5 * ef),
                written_by: None,
            });
        }

        // 11. Grazers gather on mounds.
        {
            let (on, around) = (
                mean_of(&self.graze, &self.on_mound),
                mean_of(&self.graze, &self.around_mound),
            );
            out.push(Finding {
                key: "grazers_on_mounds",
                name: "Grazers gather on mounds",
                group: Group::Brains,
                what: "The richer grass on termite mounds draws grazers, which feed there more than on the ground around.",
                source: "Mobæk et al. 2005 (J Zool 267:97); Davies et al. 2016 (Ecography 39:1)",
                test: "grazing per m² on mounds 1.3 times that around them",
                measured: format!(
                    "{:.2} times the grazing on mounds as around",
                    on / around.max(1e-9)
                ),
                fired: (!self.on_mound.is_empty() && around > 0.0).then_some(on >= 1.3 * around),
                written_by: None,
            });
        }
        out
    }
}

/// One line per status: how many emerged, and so on.
pub fn tally(f: &[Finding]) -> String {
    let count = |s: Status| f.iter().filter(|x| x.status() == s).count();
    format!(
        "{} of {} emerged; {} not yet; {} can't tell; {} written in; {} wait for brains",
        count(Status::Emerged),
        f.len(),
        count(Status::NotYet),
        count(Status::CantTell),
        count(Status::Written),
        count(Status::WaitsForBrains)
    )
}

pub fn markdown(f: &[Finding]) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "\n## Things nobody wrote\n\nPatterns real savannas show that no rule here writes directly. A tick needs the detector to fire and no rule to produce it.\n\n{}\n",
        tally(f)
    );
    for (title, g) in [
        ("Now (land and plant loops)", Group::Now),
        ("Waits for brains (animals choosing)", Group::Brains),
    ] {
        let _ = writeln!(s, "### {title}\n");
        for x in f.iter().filter(|x| x.group == g) {
            let st = x.status();
            let mark = if st == Status::Emerged { "[x]" } else { "[ ]" };
            let _ = writeln!(
                s,
                "- {mark} {}: {} ({}). {} Test: {}. This run: {}.{}",
                x.name,
                st.text(),
                x.source,
                x.what,
                x.test,
                x.measured,
                x.written_by
                    .map(|w| format!(" Written in by: {w}."))
                    .unwrap_or_default()
            );
        }
        s.push('\n');
    }
    s
}

pub fn html(f: &[Finding], esc: impl Fn(&str) -> String) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "<h2>Things nobody wrote</h2><p class=\"note\">Patterns real savannas show that no rule here writes directly. A tick needs the detector to fire and no rule to produce it. {}.</p>",
        esc(&tally(f))
    );
    for (title, g) in [
        ("Now: the land and plant loops", Group::Now),
        (
            "Waits for brains: animals choosing where to be",
            Group::Brains,
        ),
    ] {
        let _ = write!(
            s,
            "<h3 style=\"font-size:14px;margin:16px 0 4px\">{title}</h3><table><tr><th></th><th>pattern</th><th>this run</th><th>test</th><th>source</th></tr>"
        );
        for x in f.iter().filter(|x| x.group == g) {
            let st = x.status();
            let _ = write!(
                s,
                "<tr><td>{}</td><td><b>{}</b><br><span class=\"note\">{}</span>{}</td><td>{}</td><td class=\"src\">{}</td><td class=\"src\">{}</td></tr>",
                if st == Status::Emerged {
                    "✓".to_string()
                } else {
                    esc(st.text())
                },
                esc(x.name),
                esc(x.what),
                x.written_by
                    .map(|w| format!("<br><span class=\"note\">Written in by: {}</span>", esc(w)))
                    .unwrap_or_default(),
                esc(&x.measured),
                esc(x.test),
                esc(x.source)
            );
        }
        s.push_str("</table>");
    }
    s
}

pub fn json(f: &[Finding]) -> String {
    let list: Vec<_> = f
        .iter()
        .map(|x| {
            serde_json::json!({
                "key": x.key,
                "name": x.name,
                "group": match x.group { Group::Now => "now", Group::Brains => "brains" },
                "status": x.status().key(),
                "fired": x.fired,
                "measured": x.measured,
                "test": x.test,
                "source": x.source,
                "written_by": x.written_by,
            })
        })
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_counts_separate_scars() {
        // 4x4, two scars.
        let mark = [
            true, true, false, false, //
            false, false, false, false, //
            false, false, true, true, //
            false, false, false, true,
        ];
        assert_eq!(patches(4, &mark), 2);
    }

    #[test]
    fn distance_is_near_straight() {
        let d = distance(5, 4.0, |i| i == 0);
        assert_eq!(d[4], 16.0);
        assert!((d[24] - 4.0 * 4.0 * std::f64::consts::SQRT_2).abs() < 1e-9);
    }

    #[test]
    fn written_never_ticks() {
        let f = Finding {
            key: "k",
            name: "n",
            group: Group::Now,
            what: "",
            source: "",
            test: "",
            measured: String::new(),
            fired: Some(true),
            written_by: Some("a rule"),
        };
        assert_eq!(f.status(), Status::Written);
        let g = Finding {
            written_by: None,
            group: Group::Brains,
            ..f.clone()
        };
        assert_eq!(g.status(), Status::WaitsForBrains);
    }
}
